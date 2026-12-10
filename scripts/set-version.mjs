#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');

const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const SEMVER_PART = String.raw`\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?`;

const JSON_MANIFESTS = [
  'packages/figra/package.json',
  'apps/playground/package.json',
  'integrations/obsidian-figra/package.json',
  'integrations/obsidian-figra/manifest.json',
];

const RELEASE_DOC_FILES = [
  'README.md',
  'README.zh-CN.md',
  'packages/figra/README.md',
  'docs/INTEGRATIONS.md',
];

function fail(message) {
  console.error(`set-version: ${message}`);
  process.exit(1);
}

function validateSemver(ver, sourceLabel) {
  if (!SEMVER_RE.test(ver)) {
    fail(`Invalid SemVer "${ver}" from ${sourceLabel}. Expected X.Y.Z or X.Y.Z-prerelease.`);
  }
}

function readRepoFile(relPath) {
  return fs.readFileSync(path.join(REPO_ROOT, relPath), 'utf8');
}

function writeRepoFileIfChanged(relPath, nextContent) {
  const fullPath = path.join(REPO_ROOT, relPath);
  const prevContent = fs.existsSync(fullPath) ? fs.readFileSync(fullPath, 'utf8') : null;
  if (prevContent === nextContent) {
    return false;
  }
  fs.writeFileSync(fullPath, nextContent, 'utf8');
  return true;
}

function findTomlSectionRange(lines, sectionHeader) {
  const headerRe = new RegExp(`^\\[${sectionHeader.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\]\\s*(?:#.*)?$`);
  const anySectionRe = /^\[[^\]]+\]\s*(?:#.*)?$/;
  let start = -1;
  for (let i = 0; i < lines.length; i += 1) {
    if (headerRe.test(lines[i])) {
      start = i + 1;
      break;
    }
  }
  if (start === -1) {
    fail(`Missing [${sectionHeader}] section in Cargo.toml`);
  }
  let end = lines.length;
  for (let i = start; i < lines.length; i += 1) {
    if (anySectionRe.test(lines[i])) {
      end = i;
      break;
    }
  }
  return [start, end];
}

function inspectCargoVersions(cargoToml) {
  const lines = cargoToml.split(/\r?\n/);
  const [pkgStart, pkgEnd] = findTomlSectionRange(lines, 'workspace.package');
  let workspacePackageVersion = null;
  for (let i = pkgStart; i < pkgEnd; i += 1) {
    const match = lines[i].match(/^\s*version\s*=\s*"([^"]*)"/);
    if (match) {
      workspacePackageVersion = match[1];
      break;
    }
  }
  if (workspacePackageVersion === null) {
    fail('Missing version field in [workspace.package] in Cargo.toml');
  }

  const [depsStart, depsEnd] = findTomlSectionRange(lines, 'workspace.dependencies');
  const internalDeps = [];
  for (let i = depsStart; i < depsEnd; i += 1) {
    const match = lines[i].match(/^(figra-[a-z0-9-]+)\s*=\s*\{[^}]*\bversion\s*=\s*"([^"]*)"/);
    if (match) {
      internalDeps.push({ name: match[1], version: match[2] });
    }
  }

  return { workspacePackageVersion, internalDeps };
}

function updateCargoToml(cargoToml, ver) {
  const eol = cargoToml.includes('\r\n') ? '\r\n' : '\n';
  const lines = cargoToml.split(/\r?\n/);

  const [pkgStart, pkgEnd] = findTomlSectionRange(lines, 'workspace.package');
  let updatedPkg = false;
  for (let i = pkgStart; i < pkgEnd; i += 1) {
    if (/^\s*version\s*=\s*"[^"]*"/.test(lines[i])) {
      lines[i] = lines[i].replace(/^(\s*version\s*=\s*)"[^"]*"/, `$1"${ver}"`);
      updatedPkg = true;
      break;
    }
  }
  if (!updatedPkg) {
    fail('Failed to update version in [workspace.package] in Cargo.toml');
  }

  const [depsStart, depsEnd] = findTomlSectionRange(lines, 'workspace.dependencies');
  for (let i = depsStart; i < depsEnd; i += 1) {
    if (/^figra-[a-z0-9-]+\s*=\s*\{[^}]*\bversion\s*=\s*"[^"]*"/.test(lines[i])) {
      lines[i] = lines[i].replace(
        /^(figra-[a-z0-9-]+\s*=\s*\{[^}]*?\bversion\s*=\s*)"[^"]*"/,
        `$1"${ver}"`,
      );
    }
  }

  return lines.join(eol);
}

function updateReleaseDocLinks(content, ver) {
  return content
    .replace(new RegExp(`releases/tag/v${SEMVER_PART}`, 'g'), `releases/tag/v${ver}`)
    .replace(
      new RegExp(`releases/download/v${SEMVER_PART}/figra-${SEMVER_PART}\\.tgz`, 'g'),
      `releases/download/v${ver}/figra-${ver}.tgz`,
    )
    .replace(new RegExp(`'figra-${SEMVER_PART}\\.tgz'`, 'g'), `'figra-${ver}.tgz'`)
    .replace(new RegExp(`\\./figra-${SEMVER_PART}\\.tgz`, 'g'), `./figra-${ver}.tgz`)
    .replace(new RegExp(`gh release download v${SEMVER_PART}`, 'g'), `gh release download v${ver}`)
    .replace(new RegExp(`Releases \\(v${SEMVER_PART}\\)`, 'g'), `Releases (v${ver})`)
    .replace(new RegExp(`Release 下载 \\(v${SEMVER_PART}\\)`, 'g'), `Release 下载 (v${ver})`)
    .replace(new RegExp(`GitHub Releases \\(\`v${SEMVER_PART}\`\\)`, 'g'), `GitHub Releases (\`v${ver}\`)`)
    .replace(new RegExp(`Install \\(v${SEMVER_PART} `, 'g'), `Install (v${ver} `)
    .replace(new RegExp(`verified \\*\\*v${SEMVER_PART}\\*\\*`, 'g'), `verified **v${ver}**`);
}

function updateChangelog(content, ver, today) {
  const eol = content.includes('\r\n') ? '\r\n' : '\n';
  const lines = content.split(/\r?\n/);
  const unreleasedRe = /^## \[Unreleased\]\s*$/;
  const escapedVer = ver.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const versionRe = new RegExp(`^## \\[${escapedVer}\\](?:\\s|$)`);

  const hasVersionSection = lines.some((line) => versionRe.test(line.trim()));
  if (!hasVersionSection) {
    const idx = lines.findIndex((line) => unreleasedRe.test(line.trim()));
    if (idx !== -1) {
      lines[idx] = `## [${ver}] - ${today}`;
    }
  }

  const hasUnreleased = lines.some((line) => unreleasedRe.test(line.trim()));
  if (!hasUnreleased) {
    const firstReleaseIdx = lines.findIndex((line) => /^## \[/.test(line.trim()));
    if (firstReleaseIdx !== -1) {
      lines.splice(firstReleaseIdx, 0, '## [Unreleased]', '');
    }
  }

  return lines.join(eol);
}

function runCheck() {
  const versionPath = path.join(REPO_ROOT, 'VERSION');
  if (!fs.existsSync(versionPath)) {
    fail('Missing VERSION file at repository root.');
  }
  const expected = fs.readFileSync(versionPath, 'utf8').trim();
  validateSemver(expected, 'VERSION');

  const records = [{ label: 'VERSION', version: expected }];
  const { workspacePackageVersion, internalDeps } = inspectCargoVersions(readRepoFile('Cargo.toml'));
  records.push({ label: 'Cargo.toml [workspace.package]', version: workspacePackageVersion });
  for (const dep of internalDeps) {
    records.push({ label: `Cargo.toml [workspace.dependencies].${dep.name}`, version: dep.version });
  }

  for (const relPath of JSON_MANIFESTS) {
    const parsed = JSON.parse(readRepoFile(relPath));
    records.push({ label: relPath, version: String(parsed.version ?? '') });
  }

  const mismatches = records.filter((r) => r.version !== expected);
  if (mismatches.length > 0) {
    console.error(`Version mismatch against VERSION (${expected}):`);
    for (const r of records) {
      const status = r.version === expected ? 'OK' : 'MISMATCH';
      console.error(`  [${status}] ${r.label}: ${r.version}`);
    }
    process.exit(1);
  }

  console.log(`Verified unified version ${expected} across ${records.length} targets.`);
}

function runSync({ requestedVersion, noChangelog, skipCargo }) {
  let ver;
  if (requestedVersion) {
    ver = requestedVersion.trim();
    validateSemver(ver, 'CLI argument');
  } else {
    const versionPath = path.join(REPO_ROOT, 'VERSION');
    if (!fs.existsSync(versionPath)) {
      fail('Missing VERSION file and no version argument was supplied.');
    }
    ver = fs.readFileSync(versionPath, 'utf8').trim();
    validateSemver(ver, 'VERSION');
  }

  const changed = [];
  if (writeRepoFileIfChanged('VERSION', `${ver}\n`)) {
    changed.push('VERSION');
  }

  const nextCargo = updateCargoToml(readRepoFile('Cargo.toml'), ver);
  if (writeRepoFileIfChanged('Cargo.toml', nextCargo)) {
    changed.push('Cargo.toml');
  }

  for (const relPath of JSON_MANIFESTS) {
    const parsed = JSON.parse(readRepoFile(relPath));
    parsed.version = ver;
    const formatted = `${JSON.stringify(parsed, null, 2)}\n`;
    if (writeRepoFileIfChanged(relPath, formatted)) {
      changed.push(relPath);
    }
  }

  for (const relPath of RELEASE_DOC_FILES) {
    const fullPath = path.join(REPO_ROOT, relPath);
    if (!fs.existsSync(fullPath)) continue;
    const nextDoc = updateReleaseDocLinks(readRepoFile(relPath), ver);
    if (writeRepoFileIfChanged(relPath, nextDoc)) {
      changed.push(relPath);
    }
  }

  if (!noChangelog && fs.existsSync(path.join(REPO_ROOT, 'CHANGELOG.md'))) {
    const today = new Date().toISOString().slice(0, 10);
    const nextChangelog = updateChangelog(readRepoFile('CHANGELOG.md'), ver, today);
    if (writeRepoFileIfChanged('CHANGELOG.md', nextChangelog)) {
      changed.push('CHANGELOG.md');
    }
  }

  if (!skipCargo) {
    const res = spawnSync('cargo', ['metadata', '--format-version', '1'], {
      cwd: REPO_ROOT,
      stdio: ['ignore', 'ignore', 'pipe'],
      encoding: 'utf8',
    });
    if (res.status !== 0) {
      fail(`cargo metadata failed (${res.status}):\n${res.stderr ?? ''}`);
    }
  }

  if (changed.length === 0) {
    console.log(`Version ${ver} is already synchronized across all targets.`);
  } else {
    console.log(`Synchronized version ${ver} (${changed.length} file(s) updated):`);
    for (const file of changed) {
      console.log(`  - ${file}`);
    }
  }
}

function main() {
  const args = process.argv.slice(2);
  let checkOnly = false;
  let noChangelog = false;
  let skipCargo = false;
  let requestedVersion = null;

  for (const arg of args) {
    if (arg === '--check') {
      checkOnly = true;
    } else if (arg === '--no-changelog') {
      noChangelog = true;
    } else if (arg === '--skip-cargo') {
      skipCargo = true;
    } else if (arg === '-h' || arg === '--help') {
      console.log(
        'Usage:\n  node scripts/set-version.mjs --check\n  node scripts/set-version.mjs [version] [--no-changelog] [--skip-cargo]',
      );
      process.exit(0);
    } else if (arg.startsWith('-')) {
      fail(`Unknown option: ${arg}`);
    } else if (requestedVersion === null) {
      requestedVersion = arg;
    } else {
      fail(`Unexpected extra argument: ${arg}`);
    }
  }

  if (checkOnly) {
    if (requestedVersion !== null) {
      fail('--check cannot be combined with a version argument.');
    }
    runCheck();
  } else {
    runSync({ requestedVersion, noChangelog, skipCargo });
  }
}

main();
