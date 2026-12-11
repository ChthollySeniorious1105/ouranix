declare module 'three/addons/controls/OrbitControls.js' {
  import type { Camera, Vector3 } from 'three';

  export class OrbitControls {
    object: Camera;
    domElement: HTMLElement | null;
    enabled: boolean;
    target: Vector3;
    enableDamping: boolean;
    dampingFactor: number;
    constructor(object: Camera, domElement?: HTMLElement | null);
    update(deltaTime?: number | null): boolean;
    dispose(): void;
  }
}
