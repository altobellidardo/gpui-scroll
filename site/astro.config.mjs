import { defineConfig } from 'astro/config';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  site: 'https://gpui-scroll.altobellidardo.workers.dev',
  markdown: {
    shikiConfig: {
      theme: 'vesper',
    },
  },
  vite: {
    plugins: [tailwindcss()],
  },
});
