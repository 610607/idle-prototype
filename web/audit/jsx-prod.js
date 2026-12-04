// 巡检用 React 生产版时（audit/run.mjs），组件编译出来的 jsxDEV 调用改走生产版的 jsx：多出来的参数（源码位置等）不用。
export { Fragment, jsx as jsxDEV } from 'react/jsx-runtime';
