// 对话框（docs/ui-kit.md）：盖住整屏的一块，点外面关。确认类直接用 common.tsx 的 ConfirmDialog。
import type { ReactNode } from 'react';

export function Dialog({ title, children, actions, onClose }: { title: ReactNode; children: ReactNode; actions?: ReactNode; onClose: () => void }) {
  return (
    <div className="scrim" data-layer="modal" onClick={onClose}>
      <div className="dialog stack" role="dialog" aria-modal="true" onClick={(e) => e.stopPropagation()}>
        <h2 style={{ fontSize: 20 }}>{title}</h2>
        <div className="small muted">{children}</div>
        {actions ? (
          <div className="row" style={{ justifyContent: 'flex-end', marginTop: 6 }}>
            {actions}
          </div>
        ) : null}
      </div>
    </div>
  );
}
