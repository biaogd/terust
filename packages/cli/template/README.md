# Terust Solid 插件

运行 `npm install` 和 `npm run build`，从 Terust 设置的插件页面安装整个 `dist` 目录。连接 SSH 后打开插件，点击 Count 可验证界面响应。示例只读取主题。

在 `src/main.tsx` 中从 `solid-js` 导入响应式 API，从 `@terust/solid` 导入原生组件和 `host`。插件运行在 QuickJS 中，不能使用 DOM 和 Node.js API。保留 tsconfig.json 中的 jsxImportSource 配置。

`npm run dev` 监听源码并重新打包。更新已安装副本时提高 plugin.toml 中的版本并重新选择目录。
