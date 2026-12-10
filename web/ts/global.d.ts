type OuranixActionHandler = (...args: unknown[]) => void;

type OuranixLang = "zh" | "en";

interface OuranixI18nDict {
  exact?: Readonly<Record<string, string>>;
  patterns?: ReadonlyArray<readonly [string, string]>;
}

interface OuranixI18nSetOptions {
  persist?: boolean;
  emit?: boolean;
}

interface OuranixI18nApi {
  getLang(): OuranixLang;
  setLang(
    nextLang: string | null | undefined,
    options?: OuranixI18nSetOptions
  ): OuranixLang;
  toggle(): OuranixLang;
  t(text: string): string;
  refresh(): void;
}

interface OuranixUIApi {
  bindDeclarativeEvents(root?: Document | Element): void;
  registerAction(name: string, fn: OuranixActionHandler): void;
  registerActions(
    entries: Readonly<Record<string, OuranixActionHandler>>
  ): void;
  refreshMirrors(): void;
  hasAction(name: string): boolean;
}

interface Window {
  OuranixUI?: Readonly<OuranixUIApi>;
  OuranixI18n?: Readonly<OuranixI18nApi>;
  __OURANIX_I18N_EN__?: OuranixI18nDict;
  selectWorkflow?: (id: string) => Promise<void>;
}
