import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import fs from 'node:fs'
import path from 'node:path'

// En las pruebas e2e no hay backend Tauri: se inyecta un mock de la API delante de main.tsx
// (mismo mecanismo que usa matematicas-teacher).
export default defineConfig({
  plugins: [
    react(),
    {
      name: 'tauri-e2e-mock',
      enforce: 'pre',
      async transform(code, id) {
        if (process.env.VITE_E2E_TEST === 'true' && id.includes('main.tsx')) {
          const mock = fs.readFileSync(path.resolve(__dirname, 'e2e/tauri-mock.ts'), 'utf-8')
          return `${mock}\n${code}`
        }
      },
    },
  ],
  define: {
    'import.meta.env.VITE_E2E_TEST': JSON.stringify(process.env.VITE_E2E_TEST === 'true'),
  },
  build: {
    target: 'es2022',
  },
  server: {
    port: 5173,
    strictPort: true,
  },
})