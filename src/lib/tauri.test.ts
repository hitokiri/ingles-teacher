import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { health, onEvent } from './tauri'
import { mockInvoke, mockListen } from '../test-setup'

describe('tauri', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
    vi.mocked(listen).mockReset()
  })

  it('health() llama al comando health del backend', async () => {
    const payload = {
      ok: true,
      version: '0.1.0',
      os: 'macos',
      arch: 'aarch64',
      audio: { stt: false, tts: false },
    }
    vi.mocked(invoke).mockResolvedValue(payload)

    await expect(health()).resolves.toEqual(payload)
    expect(mockInvoke).toHaveBeenCalledWith('health')
  })

  it('onEvent se suscribe y devuelve la forma de cancelarla', async () => {
    const unlisten = vi.fn()
    vi.mocked(listen).mockResolvedValue(unlisten)

    const cancel = await onEvent<string>('partial-transcript', () => {})

    expect(mockListen).toHaveBeenCalled()
    expect(cancel).toBe(unlisten)
  })
})