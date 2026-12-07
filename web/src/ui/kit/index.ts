// 基本界面部件（docs/ui-kit.md）。新界面先从这里拿；这里没有的，先加进来再用，不在页面里散写。
export { cx } from './cx';
export { Button, PrimaryKey, MoreKey, Stepper } from './Button';
export type { ButtonProps, ButtonVariant } from './Button';
export { ActionBar, MoreSheet } from './ActionBar';
export { Chip, Badge, RoundKey } from './Tag';
export { Card, ListRow, ListButton, Empty } from './Card';
export { Tabs, Segmented } from './Tabs';
export type { TabItem } from './Tabs';
export { Dialog } from './Dialog';
export { NavBar, NavKey } from './NavBar';
// 已有的通用块，先从 common.tsx 转出来，以后搬进 kit/。
export { Section, Bar, HpShieldBar } from './Layout';
export type { Tone } from './Layout';
// 带游戏上下文的整页和确认框仍在 common.tsx（要读局面、面包屑）。
export { Page, ConfirmDialog } from '../common';
