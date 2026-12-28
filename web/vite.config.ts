/// <reference types="vitest/config" />
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

// The app is a set of static files that Tauri embeds in the executable (`frontendDist` in
// tauri.conf.json). There is no server, so every page renders in the browser from index.html.
export default defineConfig({
  server: { port: 5173, strictPort: true },
  // WebView2 is always current, so nothing has to be rewritten for old browsers.
  build: { target: 'esnext' },
  plugins: [
    sveltekit({
      preprocess: vitePreprocess(),
      compilerOptions: { runes: true },
      adapter: adapter({ pages: 'build', assets: 'build', fallback: 'index.html', strict: true }),
    }),
  ],
  test: {
    // A test that runs no assertions fails instead of silently passing.
    expect: { requireAssertions: true },
    projects: [
      {
        extends: true,
        test: {
          name: 'unit',
          environment: 'node',
          include: ['src/**/*.test.ts'],
          exclude: ['src/**/*.svelte.test.ts', 'src/**/*.test.svelte.ts'],
        },
      },
      {
        extends: true,
        // Svelte's browser build, so components can be mounted under jsdom.
        resolve: { conditions: ['browser', 'module', 'svelte', 'development', 'production'] },
        test: {
          name: 'components',
          environment: 'jsdom',
          include: ['src/**/*.test.svelte.ts'],
          setupFiles: ['./vitest.setup.ts'],
        },
      },
    ],
  },
});
