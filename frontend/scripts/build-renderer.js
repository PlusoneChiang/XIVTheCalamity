const path = require('path');
const ts = require('typescript');

async function main() {
  const { build } = await import('vite');
  const { viteSingleFile } = await import('vite-plugin-singlefile');
  const onwarn = (warning, warn) => {
    // shortcut: 上游註解被 Rollup 誤認為 PURE 標記，待 @scure/base 修正後移除此過濾。
    if (warning.code === 'INVALID_ANNOTATION' && warning.id?.includes('/node_modules/@scure/base/')) return;
    warn(warning);
  };

  console.log('Building login page...');
  await build({
    configFile: false,
    root: path.resolve(__dirname, '../src/renderer'),
    build: {
      outDir: path.resolve(__dirname, '../dist'),
      emptyOutDir: true,
      assetsInlineLimit: 100000000,
      rollupOptions: {
        onwarn,
        input: {
          login: path.resolve(__dirname, '../src/renderer/pages/login/index.html'),
        },
      },
    },
    plugins: [
      viteSingleFile()
    ],
  });

  console.log('Building settings page...');
  await build({
    configFile: false,
    root: path.resolve(__dirname, '../src/renderer'),
    build: {
      outDir: path.resolve(__dirname, '../dist'),
      emptyOutDir: false,
      assetsInlineLimit: 100000000,
      rollupOptions: {
        onwarn,
        input: {
          settings: path.resolve(__dirname, '../src/renderer/pages/settings/settings.html'),
        },
      },
    },
    plugins: [
      viteSingleFile()
    ],
  });

  console.log('Copying built files to dist root and cleaning up...');
  const fs = require('fs');
  fs.copyFileSync(
    path.resolve(__dirname, '../dist/pages/login/index.html'),
    path.resolve(__dirname, '../dist/login.html')
  );
  fs.copyFileSync(
    path.resolve(__dirname, '../dist/pages/settings/settings.html'),
    path.resolve(__dirname, '../dist/settings.html')
  );
  fs.rmSync(path.resolve(__dirname, '../dist/pages'), { recursive: true, force: true });

  const newsLinks = path.resolve(__dirname, '../src/renderer/utils/newsLinks.ts');
  const { outputText } = ts.transpileModule(fs.readFileSync(newsLinks, 'utf8'), {
    fileName: newsLinks,
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None }
  });
  fs.writeFileSync(path.resolve(__dirname, '../dist/news_links.js'), outputText);

  console.log('Build completed successfully!');
}

main().catch(err => {
  console.error('Build failed:', err);
  process.exit(1);
});
