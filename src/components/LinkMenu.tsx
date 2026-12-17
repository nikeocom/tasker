import { useEffect, useState, type MouseEvent } from "react";
import { createPortal } from "react-dom";

interface MenuState {
  x: number;
  y: number;
  url: string;
  copied: boolean;
}

export function useLinkMenu() {
  const [menu, setMenu] = useState<MenuState | null>(null);

  useEffect(() => {
    if (!menu) return;
    const close = (event: Event) => {
      const target = event.target;
      if (target instanceof Element && target.closest("[data-link-menu]")) return;
      setMenu(null);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMenu(null);
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [menu]);

  function onLinkContextMenu(event: MouseEvent, url: string) {
    event.preventDefault();
    const left = Math.max(8, Math.min(event.clientX, window.innerWidth - 196));
    const top = Math.max(8, Math.min(event.clientY, window.innerHeight - 48));
    setMenu({ x: left, y: top, url, copied: false });
  }

  async function copy() {
    if (!menu) return;
    await copyText(menu.url);
    setMenu({ ...menu, copied: true });
    window.setTimeout(() => setMenu(null), 700);
  }

  const menuNode = menu
    ? createPortal(
        <div className="link-menu" data-link-menu style={{ left: menu.x, top: menu.y }}>
          <button type="button" onClick={() => void copy()}>
            {menu.copied ? "Скопировано" : "Копировать ссылку"}
          </button>
        </div>,
        document.body,
      )
    : null;

  return { onLinkContextMenu, menu: menuNode };
}

async function copyText(value: string) {
  try {
    await navigator.clipboard.writeText(value);
    return;
  } catch {
    // The webview can refuse the async clipboard. The selection fallback still copies.
  }
  const area = document.createElement("textarea");
  area.value = value;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.left = "-9999px";
  document.body.appendChild(area);
  area.select();
  document.execCommand("copy");
  area.remove();
}
