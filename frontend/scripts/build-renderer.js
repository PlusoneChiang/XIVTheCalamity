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

  const fs = require('fs');
  for (const [page, file] of Object.entries({
    login: 'login/index.html',
    settings: 'settings/settings.html',
    benchmark: 'settings/benchmark.html',
  })) {
    console.log(`Building ${page} page...`);
    await build({
      configFile: false,
      root: path.resolve(__dirname, '../src/renderer'),
      build: {
        outDir: path.resolve(__dirname, '../dist'),
        emptyOutDir: page === 'login',
        assetsInlineLimit: 100000000,
        rollupOptions: {
          onwarn,
          input: { [page]: path.resolve(__dirname, '../src/renderer/pages', file) },
        },
      },
      plugins: [viteSingleFile()],
    });
    fs.copyFileSync(
      path.resolve(__dirname, '../dist/pages', file),
      path.resolve(__dirname, `../dist/${page}.html`)
    );
  }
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
