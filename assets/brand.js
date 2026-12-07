// The product menu (src/ui/brand.rs) opens on hover for mouse users; click
// and keyboard use the popover's own toggle. A short close delay lets the
// pointer cross the gap between the mark and the menu. From @slopkit/brand's
// Header.astro.
const fine = matchMedia('(hover: hover) and (pointer: fine)');
for (const root of document.querySelectorAll('[data-sk-switcher]')) {
  const menu = root.querySelector('[popover]');
  if (!menu) continue;
  let timer;
  const open = () => {
    clearTimeout(timer);
    if (fine.matches && !menu.matches(':popover-open')) menu.showPopover();
  };
  const close = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (fine.matches && menu.matches(':popover-open')) menu.hidePopover();
    }, 180);
  };
  root.addEventListener('pointerenter', open);
  root.addEventListener('pointerleave', close);
  menu.addEventListener('pointerenter', open);
  menu.addEventListener('pointerleave', close);
}
