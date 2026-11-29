/**
 * Type declarations for react-dock@0.2.4.
 *
 * react-dock is a CJS package from 2015 that predates DefinitelyTyped.
 * This hand-authored declaration gives us strict TypeScript coverage while
 * the underlying library renders via its compiled ES5 class component.
 *
 * Required by T04 (ARN-UI-001.05): the lockfile must commit a package set
 * that compiles cleanly under strict TypeScript.
 */
declare module 'react-dock' {
  import type { Component, CSSProperties, ReactNode } from 'react';

  export interface DockProps {
    /** Edge to dock to. Default: 'left'. */
    position?: 'left' | 'right' | 'top' | 'bottom';
    /** z-index of the dock container. Default: 99999999. */
    zIndex?: number;
    /** If true, `size` is a fraction 0–1 of the viewport; otherwise px. Default: true. */
    fluid?: boolean;
    /** Controlled size (fraction or px depending on `fluid`). */
    size?: number;
    /** Uncontrolled initial size. Default: 0.3. */
    defaultSize?: number;
    /** Dim-layer mode: 'none' shows no dim, 'transparent' allows click-through, 'opaque' blocks. */
    dimMode?: 'none' | 'transparent' | 'opaque';
    /** Whether the dock is visible. Default: true. */
    isVisible?: boolean;
    /** Called when the user clicks the dim layer in 'opaque' mode. */
    onVisibleChange?: (isVisible: boolean) => void;
    /** Called continuously while the user drags the resize handle. */
    onSizeChange?: (size: number) => void;
    /** Additional styles for the dim overlay. */
    dimStyle?: CSSProperties;
    /** Additional styles for the dock panel. */
    dockStyle?: CSSProperties;
    /** Transition duration in milliseconds. Default: 200. */
    duration?: number;
    /** Panel content. */
    children?: ReactNode;
  }

  /**
   * Resizable dockable panel rendered as a fixed overlay.
   *
   * react-dock renders a `position: fixed` panel at the specified edge of the
   * viewport. It does not use CSS flexbox to push page content; it overlays
   * the main content.  For the P0 workbench, the center React Flow canvas is
   * positioned absolutely beneath the dock panels.
   */
  class Dock extends Component<DockProps> {}

  export default Dock;
}
