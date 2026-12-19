/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_E2E_TEST?: boolean
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}