/** Tipos minimos de la API de Tauri inyectada en la ventana (usada por src/lib/tauri.ts). */
interface Window {
  __TAURI_INTERNALS__?: {
    invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
    transformCallback?: (cb: unknown) => unknown
    unregisterCallback?: (id: number) => void
  }
  __TAURI__?: {
    core: { invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> }
    events: {
      listen: (event: string, cb: (payload: unknown) => void) => Promise<{ unlisten: () => void }>
      emit: (event: string, payload?: unknown) => Promise<void>
    }
  }
}