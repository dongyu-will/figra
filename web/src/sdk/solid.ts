import * as solid from 'solid-js';
import { registerFigraElement, type FigraDiagramElement } from './figra-element.js';
import type {
  DisplayList,
  FigraInteractionDetail,
  LabelVisibility,
  SceneJson,
  ThemePreference,
} from './types.js';

export interface FigraDiagramProps {
  dsl?: string | null;
  scene?: SceneJson | string | null;
  theme?: ThemePreference;
  labels?: LabelVisibility;
  width?: number | null;
  height?: number | null;
  interactive?: boolean;
  responsive?: boolean;
  lightbox?: boolean;
  scrollGuard?: boolean;
  transparent?: boolean;
  labelDraggable?: boolean;
  panZoomEnabled?: boolean;
  wasmUrl?: string;
  selectedNode?: string | null;
  class?: string;
  className?: string;
  ref?: (el: FigraDiagramElement) => void;
  onRendered?: (dl: DisplayList) => void;
  onError?: (err: Error) => void;
  onInteraction?: (detail: FigraInteractionDetail) => void;
}

interface PropsSnapshot {
  dsl: string | null | undefined;
  scene: SceneJson | string | null | undefined;
  theme: ThemePreference | undefined;
  labels: LabelVisibility | undefined;
  width: number | null | undefined;
  height: number | null | undefined;
  interactive: boolean | undefined;
  responsive: boolean | undefined;
  lightbox: boolean | undefined;
  scrollGuard: boolean | undefined;
  transparent: boolean | undefined;
  labelDraggable: boolean | undefined;
  panZoomEnabled: boolean | undefined;
  wasmUrl: string | undefined;
  selectedNode: string | null | undefined;
  className: string | undefined;
  ref: ((el: FigraDiagramElement) => void) | undefined;
  onRendered: ((dl: DisplayList) => void) | undefined;
  onError: ((err: Error) => void) | undefined;
  onInteraction: ((detail: FigraInteractionDetail) => void) | undefined;
}

function snapshotProps(props: FigraDiagramProps): PropsSnapshot {
  return {
    dsl: props.dsl,
    scene: props.scene,
    theme: props.theme,
    labels: props.labels,
    width: props.width,
    height: props.height,
    interactive: props.interactive,
    responsive: props.responsive,
    lightbox: props.lightbox,
    scrollGuard: props.scrollGuard,
    transparent: props.transparent,
    labelDraggable: props.labelDraggable,
    panZoomEnabled: props.panZoomEnabled,
    wasmUrl: props.wasmUrl,
    selectedNode: props.selectedNode,
    className: props.class ?? props.className,
    ref: props.ref,
    onRendered: props.onRendered,
    onError: props.onError,
    onInteraction: props.onInteraction,
  };
}

function applySnapshot(
  el: FigraDiagramElement,
  snap: PropsSnapshot,
  callbacks: {
    onRendered?: (dl: DisplayList) => void;
    onError?: (err: Error) => void;
    onInteraction?: (detail: FigraInteractionDetail) => void;
    lastRef?: (el: FigraDiagramElement) => void;
  },
): void {
  callbacks.onRendered = snap.onRendered;
  callbacks.onError = snap.onError;
  callbacks.onInteraction = snap.onInteraction;

  el.className = snap.className ?? '';
  el.wasmUrl = snap.wasmUrl ?? '';
  el.theme = snap.theme ?? 'light';
  el.labels = snap.labels ?? 'all';
  el.width = snap.width ?? null;
  el.height = snap.height ?? null;
  el.interactive = snap.interactive ?? false;
  el.responsive = snap.responsive ?? true;
  el.lightbox = snap.lightbox ?? false;
  el.scrollGuard = snap.scrollGuard ?? false;
  el.transparent = snap.transparent ?? false;
  el.labelDraggable = snap.labelDraggable ?? false;
  el.panZoomEnabled = snap.panZoomEnabled ?? true;
  el.selectedNode = snap.selectedNode ?? null;

  if (snap.dsl !== undefined && snap.dsl !== null) {
    el.dsl = snap.dsl;
  } else if (snap.scene !== undefined && snap.scene !== null) {
    el.scene = snap.scene;
  } else {
    el.dsl = null;
    el.scene = null;
  }

  if (snap.ref && snap.ref !== callbacks.lastRef) {
    callbacks.lastRef = snap.ref;
    snap.ref(el);
  }
}

export function FigraDiagram(props: FigraDiagramProps): FigraDiagramElement | null {
  if (typeof document === 'undefined') {
    return null;
  }

  registerFigraElement();
  const el = document.createElement('figra-diagram') as FigraDiagramElement;

  const callbacks: {
    onRendered?: (dl: DisplayList) => void;
    onError?: (err: Error) => void;
    onInteraction?: (detail: FigraInteractionDetail) => void;
    lastRef?: (el: FigraDiagramElement) => void;
  } = {};

  const attachEvents = (): (() => void) => {
    const onRendered = (ev: Event): void => {
      callbacks.onRendered?.((ev as CustomEvent<DisplayList>).detail);
    };
    const onError = (ev: Event): void => {
      callbacks.onError?.((ev as CustomEvent<Error>).detail);
    };
    const onInteraction = (ev: Event): void => {
      callbacks.onInteraction?.((ev as CustomEvent<FigraInteractionDetail>).detail);
    };
    el.addEventListener('figra-rendered', onRendered);
    el.addEventListener('figra-error', onError);
    el.addEventListener('figra-interaction', onInteraction);
    return () => {
      el.removeEventListener('figra-rendered', onRendered);
      el.removeEventListener('figra-error', onError);
      el.removeEventListener('figra-interaction', onInteraction);
    };
  };

  if (typeof solid.onSettled === 'function') {
    // SolidJS 2.0 path: split compute & apply phases, return cleanup directly from onSettled
    solid.createEffect(
      () => snapshotProps(props),
      (snap) => {
        applySnapshot(el, snap, callbacks);
      },
    );
    solid.onSettled(() => attachEvents());
  } else {
    // SolidJS 1.x fallback path
    const detach = attachEvents();
    solid.createEffect(() => {
      applySnapshot(el, snapshotProps(props), callbacks);
    });
    if (typeof solid.onCleanup === 'function') {
      solid.onCleanup(detach);
    }
  }

  return el;
}
