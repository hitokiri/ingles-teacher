import { vi } from 'vitest'
// Extension de Vitest con los matchers de jest-dom (toBeInTheDocument, etc.)
import '@testing-library/jest-dom/vitest'

//Mocks de la API de Tauri: en las pruebas unitarias no hay backend Rust.
const { mockInvoke, mockListen, mockEmit } = vi.hoisted(() => ({
  mockInvoke: vi.fn(),
  // listen() resuelve a la funcion que cancela la suscripcion
  mockListen: vi.fn(() => Promise.resolve(vi.fn())),
  mockEmit: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen: mockListen, emit: mockEmit }))

// La app esta en espanol por defecto
Object.defineProperty(navigator, 'language', { value: 'es-MX', configurable: true })

export { mockInvoke, mockListen, mockEmit }