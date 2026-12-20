// Globales que solo existen en las pruebas e2e (los inyecta e2e/tauri-mock.ts).
interface Window {
  __e2e_emit?: (event: string, payload: unknown) => void
  __e2e_last_chat_topic?: () => string | null
}