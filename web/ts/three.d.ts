declare module "three" {
  export const ACESFilmicToneMapping: number;
  export const SRGBColorSpace: string;
  export const RGBAFormat: number;
  export const NearestFilter: number;
  export const UnsignedIntType: number;
  export const FrontSide: number;
  export const DoubleSide: number;

  export class Color {
    r: number;
    g: number;
    b: number;
    constructor(r?: number | string | Color, g?: number, b?: number);
    set(value: number | string | Color): this;
    setRGB(r: number, g: number, b: number): this;
    setHex(hex: number): this;
    getHex(): number;
    copy(c: Color): this;
  }

  export class Vector2 {
    x: number;
    y: number;
    constructor(x?: number, y?: number);
    set(x: number, y: number): this;
  }

  export class Vector3 {
    x: number;
    y: number;
    z: number;
    constructor(x?: number, y?: number, z?: number);
    set(x: number, y: number, z: number): this;
    copy(v: Vector3): this;
    add(v: Vector3): this;
    sub(v: Vector3): this;
    subVectors(a: Vector3, b: Vector3): this;
    addVectors(a: Vector3, b: Vector3): this;
    addScaledVector(v: Vector3, s: number): this;
    crossVectors(a: Vector3, b: Vector3): this;
    multiplyScalar(s: number): this;
    divideScalar(s: number): this;
    normalize(): this;
    length(): number;
    lengthSq(): number;
    distanceTo(v: Vector3): number;
    distanceToSquared(v: Vector3): number;
    dot(v: Vector3): number;
    clone(): Vector3;
    applyMatrix4(m: Matrix4): this;
    transformDirection(m: Matrix4): this;
    applyQuaternion(q: Quaternion): this;
    lerpVectors(v1: Vector3, v2: Vector3, alpha: number): this;
  }

  export class Vector4 {
    x: number;
    y: number;
    z: number;
    w: number;
    constructor(x?: number, y?: number, z?: number, w?: number);
    set(x: number, y: number, z: number, w: number): this;
    copy(v: Vector4): this;
  }

  export class Quaternion {
    x: number;
    y: number;
    z: number;
    w: number;
    constructor(x?: number, y?: number, z?: number, w?: number);
    set(x: number, y: number, z: number, w: number): this;
    copy(q: Quaternion): this;
    normalize(): this;
    multiply(q: Quaternion): this;
    setFromEuler(euler: Object3D["rotation"]): this;
    slerpQuaternions(qa: Quaternion, qb: Quaternion, t: number): this;
  }

  export class Matrix4 {
    elements: number[];
    constructor();
    identity(): this;
    copy(m: Matrix4): this;
    multiplyMatrices(a: Matrix4, b: Matrix4): this;
    makeRotationFromQuaternion(q: Quaternion): this;
    makeScale(x: number, y: number, z: number): this;
    setPosition(x: number | Vector3, y?: number, z?: number): this;
  }

  export class Object3D {
    name: string;
    uuid: string;
    position: Vector3;
    rotation: {
      x: number;
      y: number;
      z: number;
      order?: string;
      set(x: number, y: number, z: number, order?: string): void;
    };
    quaternion: Quaternion;
    scale: Vector3;
    up: Vector3;
    visible: boolean;
    renderOrder: number;
    frustumCulled: boolean;
    matrixAutoUpdate: boolean;
    matrixWorld: Matrix4;
    parent: Object3D | null;
    children: Object3D[];
    userData: Record<string, unknown>;
    geometry?: BufferGeometry;
    material?: Material | Material[];
    constructor();
    add(...objects: Object3D[]): this;
    remove(...objects: Object3D[]): this;
    clear(): this;
    lookAt(x: Vector3 | number, y?: number, z?: number): void;
    traverse(callback: (object: Object3D) => void): void;
    updateMatrix(): void;
    updateMatrixWorld(force?: boolean): void;
  }

  export class Group extends Object3D {}

  export class FogExp2 {
    color: Color;
    density: number;
    constructor(color: number | string | Color, density?: number);
  }

  export class Scene extends Object3D {
    background: Color | Texture | null;
    fog: FogExp2 | null;
    overrideMaterial: Material | null;
  }

  export class Camera extends Object3D {
    matrixWorldInverse: Matrix4;
    projectionMatrix: Matrix4;
    projectionMatrixInverse: Matrix4;
    getWorldDirection(target: Vector3): Vector3;
  }

  export class PerspectiveCamera extends Camera {
    fov: number;
    aspect: number;
    near: number;
    far: number;
    constructor(fov?: number, aspect?: number, near?: number, far?: number);
    updateProjectionMatrix(): void;
  }

  export class OrthographicCamera extends Camera {
    left: number;
    right: number;
    top: number;
    bottom: number;
    near: number;
    far: number;
    constructor(
      left?: number,
      right?: number,
      top?: number,
      bottom?: number,
      near?: number,
      far?: number
    );
    updateProjectionMatrix(): void;
  }

  export class Texture {
    image: TexImageSource | { data?: ArrayBufferView; width: number; height: number } | null;
    magFilter: number;
    minFilter: number;
    type: number;
    format: number;
    colorSpace: string;
    generateMipmaps: boolean;
    flipY: boolean;
    needsUpdate: boolean;
    constructor(image?: TexImageSource | null);
    dispose(): void;
  }

  export class DataTexture extends Texture {
    constructor(
      data: ArrayBufferView,
      width: number,
      height: number,
      format?: number,
      type?: number
    );
  }

  export class CanvasTexture extends Texture {
    constructor(canvas: HTMLCanvasElement);
  }

  export class DepthTexture extends Texture {
    constructor(width: number, height: number, type?: number);
  }

  export class TextureLoader {
    constructor();
    load(
      url: string,
      onLoad?: (texture: Texture) => void,
      onProgress?: (event: ProgressEvent) => void,
      onError?: (err: unknown) => void
    ): Texture;
  }

  export class WebGLRenderTarget {
    width: number;
    height: number;
    texture: Texture;
    depthTexture: DepthTexture | null;
    constructor(width: number, height: number, options?: { minFilter?: number; magFilter?: number; depthBuffer?: boolean; depthTexture?: DepthTexture });
    setSize(width: number, height: number): void;
    dispose(): void;
  }

  export interface IUniform<T = unknown> {
    value: T;
  }

  export class Material {
    side: number;
    transparent: boolean;
    opacity: number;
    depthWrite: boolean;
    depthTest: boolean;
    needsUpdate: boolean;
    dispose(): void;
  }

  interface MaterialParameters {
    side?: number; transparent?: boolean; opacity?: number; depthWrite?: boolean; depthTest?: boolean;
  }
  type Uniforms = Record<string, IUniform>;
  export class ShaderMaterial<U extends Uniforms = Uniforms> extends Material {
    uniforms: U;
    uniformsNeedUpdate?: boolean;
    vertexShader: string;
    fragmentShader: string;
    glslVersion?: string | null;
    polygonOffset?: boolean;
    polygonOffsetFactor?: number;
    polygonOffsetUnits?: number;
    constructor(parameters?: MaterialParameters & { uniforms?: U; vertexShader?: string; fragmentShader?: string });
  }

  export class MeshBasicMaterial extends Material {
    color: Color;
    map: Texture | null;
    wireframe?: boolean;
    constructor(parameters?: MaterialParameters & { color?: Color | number | string; map?: Texture; wireframe?: boolean; alphaTest?: number });
  }

  export class LineBasicMaterial extends Material {
    color: Color;
    constructor(parameters?: MaterialParameters & { color?: Color | number | string; linewidth?: number });
  }

  export class InterleavedBuffer {
    array: ArrayBufferView;
    stride: number;
    count: number;
    needsUpdate: boolean;
    constructor(array: ArrayBufferView, stride: number);
  }

  export interface VertexAttribute {
    readonly count: number;
    needsUpdate: boolean;
    getX(index: number): number;
    getY(index: number): number;
    setXY(index: number, x: number, y: number): this;
  }

  export class InterleavedBufferAttribute implements VertexAttribute {
    readonly count: number;
    needsUpdate: boolean;
    getX(index: number): number;
    getY(index: number): number;
    setXY(index: number, x: number, y: number): this;
    data: InterleavedBuffer;
    itemSize: number;
    offset: number;
    normalized: boolean;
    constructor(
      interleavedBuffer: InterleavedBuffer,
      itemSize: number,
      offset: number,
      normalized?: boolean
    );
  }

  export class BufferGeometry {
    attributes: Record<string, VertexAttribute>;
    boundingSphere: { center: Vector3; radius: number } | null;
    boundingBox: { min: Vector3; max: Vector3 } | null;
    constructor();
    setAttribute(name: string, attribute: VertexAttribute): this;
    setIndex(index: VertexAttribute | number[] | null): this;
    setFromPoints(points: Vector3[]): this;
    computeBoundingSphere(): void;
    computeBoundingBox(): void;
    translate(x: number, y: number, z: number): this;
    rotateX(angle: number): this;
    rotateY(angle: number): this;
    rotateZ(angle: number): this;
    scale(x: number, y: number, z: number): this;
    dispose(): void;
  }

  export class BoxGeometry extends BufferGeometry {
    constructor(width?: number, height?: number, depth?: number);
  }

  export class PlaneGeometry extends BufferGeometry {
    constructor(
      width?: number,
      height?: number,
      widthSegments?: number,
      heightSegments?: number
    );
  }

  export class SphereGeometry extends BufferGeometry {
    constructor(
      radius?: number,
      widthSegments?: number,
      heightSegments?: number
    );
  }

  export class CylinderGeometry extends BufferGeometry {
    constructor(
      radiusTop?: number,
      radiusBottom?: number,
      height?: number,
      radialSegments?: number,
      heightSegments?: number,
      openEnded?: boolean
    );
  }

  export class OctahedronGeometry extends BufferGeometry {
    constructor(radius?: number, detail?: number);
  }

  export class TorusGeometry extends BufferGeometry {
    constructor(
      radius?: number,
      tube?: number,
      radialSegments?: number,
      tubularSegments?: number
    );
  }

  export class EdgesGeometry extends BufferGeometry {
    constructor(geometry: BufferGeometry, thresholdAngle?: number);
  }

  export class Mesh extends Object3D {
    geometry: BufferGeometry;
    material: Material | Material[];
    isMesh: true;
    constructor(geometry?: BufferGeometry, material?: Material | Material[]);
  }

  export class Line extends Object3D {
    geometry: BufferGeometry;
    material: Material | Material[];
    constructor(geometry?: BufferGeometry, material?: Material | Material[]);
  }

  export class LineSegments extends Line {}

  export class GridHelper extends LineSegments {
    constructor(
      size?: number,
      divisions?: number,
      colorCenterLine?: number | Color,
      colorGrid?: number | Color
    );
  }

  export class CatmullRomCurve3 {
    points: Vector3[];
    constructor(
      points?: Vector3[],
      closed?: boolean,
      curveType?: string,
      tension?: number
    );
    getPoints(divisions?: number): Vector3[];
    getPoint(t: number, optionalTarget?: Vector3): Vector3;
  }

  export interface Intersection {
    distance: number;
    point: Vector3;
    face?: { normal: Vector3; a: number; b: number; c: number } | null;
    faceIndex?: number | null;
    object: Object3D;
  }

  export class Raycaster {
    ray: {
      origin: Vector3;
      direction: Vector3;
      intersectPlane: (plane: { normal: Vector3; constant: number }, target: Vector3) => Vector3 | null;
    };
    near: number;
    far: number;
    constructor(
      origin?: Vector3,
      direction?: Vector3,
      near?: number,
      far?: number
    );
    setFromCamera(coords: Vector2, camera: Camera): void;
    intersectObjects(
      objects: Object3D[],
      recursive?: boolean,
      optionalTarget?: Intersection[]
    ): Intersection[];
    intersectObject(
      object: Object3D,
      recursive?: boolean,
      optionalTarget?: Intersection[]
    ): Intersection[];
  }

  export class Clock {
    constructor(autoStart?: boolean);
    getDelta(): number;
    getElapsedTime(): number;
  }

  export class WebGLRenderer {
    domElement: HTMLCanvasElement;
    toneMapping: number;
    toneMappingExposure: number;
    outputColorSpace: string;
    autoClear: boolean;
    properties: { get(object: Texture): { __webglTexture?: WebGLTexture } };
    info: { render: { calls: number; triangles: number }; memory: { geometries: number; textures: number } };
    constructor(parameters?: { canvas?: HTMLCanvasElement; antialias?: boolean; powerPreference?: WebGLPowerPreference });
    getContext(): WebGL2RenderingContext;
    setPixelRatio(value: number): void;
    setSize(width: number, height: number, updateStyle?: boolean): void;
    setRenderTarget(renderTarget: WebGLRenderTarget | null): void;
    clear(color?: boolean, depth?: boolean, stencil?: boolean): void;
    render(scene: Object3D, camera: Camera): void;
    dispose(): void;
  }
}
