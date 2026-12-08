type OuranixActionHandler = (...args: unknown[]) => void;

interface OuranixUIApi {
  bindDeclarativeEvents(root?: Document | Element): void;
  registerAction(name: string, fn: OuranixActionHandler): void;
  registerActions(entries: Readonly<Record<string, OuranixActionHandler>>): void;
  hasAction(name: string): boolean;
}

interface Window {
  OuranixUI?: Readonly<OuranixUIApi>;
}
