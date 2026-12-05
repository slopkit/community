// Small enhancements for the Suggestion screens. Every form here works
// without this file; it only saves a click or a round trip.

const BADGE = { open: 'neutral', roadmap: 'primary', shipped: 'success', duplicate: 'muted', rejected: 'danger' };

function debounce(fn, ms) {
  let timer;
  return (...args) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...args), ms);
  };
}

function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  node.append(...children);
  return node;
}

// Filters (Status, Project) apply as soon as one changes.
for (const form of document.querySelectorAll('form[data-autosubmit]')) {
  if (form.dataset.bound) continue;
  form.dataset.bound = '1';
  form.addEventListener('change', (event) => {
    if (event.target.matches('select')) form.requestSubmit();
  });
}

// Similar suggestions under the title field, while typing.
const title = document.querySelector('input[data-similar]');
const box = document.getElementById('similar');
if (title && box && !title.dataset.bound) {
  title.dataset.bound = '1';
  const list = box.querySelector('ul');
  let controller;
  const search = debounce(async () => {
    const q = title.value.trim();
    controller?.abort();
    if (q.length < 3) {
      box.hidden = true;
      list.replaceChildren();
      return;
    }
    controller = new AbortController();
    const params = new URLSearchParams({ q });
    if (title.dataset.similarExcept) params.set('except', title.dataset.similarExcept);
    try {
      const response = await fetch(`/suggestions/similar?${params}`, { signal: controller.signal });
      if (!response.ok) return;
      const hints = await response.json();
      list.replaceChildren(...hints.map((h) => el('li', {},
        el('vk-badge', { variant: BADGE[h.status] ?? 'neutral', size: 'sm', icon: h.icon }, h.label),
        el('span', { class: 'similar__title' }, el('a', { class: 'link', href: h.url }, h.title)),
        el('span', { class: 'mono' }, `#${h.id}`),
        el('span', { class: 'mono similar__votes', 'aria-label': `${h.votes} votes` },
          el('vk-icon', { name: 'arrow_up', size: '13' }), String(h.votes)),
      )));
      box.hidden = hints.length === 0;
    } catch (error) {
      if (error.name !== 'AbortError') console.warn('similar suggestions:', error);
    }
  }, 250);
  title.addEventListener('input', search);
}

// The Duplicate picker searches the hub as the Admin types.
for (const picker of document.querySelectorAll('vk-combobox[data-search]')) {
  if (picker.dataset.bound) continue;
  picker.dataset.bound = '1';
  let controller;
  picker.addEventListener('vk-search', async (event) => {
    controller?.abort();
    controller = new AbortController();
    const url = `${picker.dataset.search}&q=${encodeURIComponent(event.detail.value ?? '')}`;
    picker.setAttribute('loading', '');
    try {
      const response = await fetch(url, { signal: controller.signal });
      if (response.ok) picker.setAttribute('options', JSON.stringify(await response.json()));
    } catch (error) {
      if (error.name !== 'AbortError') console.warn('original search:', error);
    } finally {
      picker.removeAttribute('loading');
    }
  });
}
