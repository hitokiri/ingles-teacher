import { describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import App from './App'
import { MODULES } from './lib/modules'

describe('App', () => {
  it('muestra el nombre de la app y el mapa de modulos', async () => {
    vi.mocked(invoke).mockResolvedValue({
      ok: true,
      version: '0.1.0',
      os: 'macos',
      arch: 'aarch64',
      audio: { stt: false, tts: false },
    })

    render(<App />)

    expect(screen.getByRole('heading', { level: 1, name: 'Inglés Teacher' })).toBeInTheDocument()
    expect(screen.getByRole('status')).toBeInTheDocument()
    for (const m of MODULES) {
      expect(screen.getByTestId(`module-${m.id}`)).toBeInTheDocument()
    }
  })
})