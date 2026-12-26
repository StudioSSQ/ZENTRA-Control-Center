import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// Configuracao fixa para o Tauri 2: sem rede externa e com porta previsivel.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    host: '127.0.0.1',
  },
  build: {
    target: 'es2022',
  },
});
