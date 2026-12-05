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

// Votes go through fetch: no reload, and every button and count for the
// same Suggestion on the page follows. vk-vote toggles optimistically when
// its event is cancelled; the server's answer then sets the real count (a
// Member who also voted for a Duplicate counts once). Without this file the
// form posts and the page comes back to the same row.
const VOTE_LABEL = (title, voted) => (voted ? `Remove your vote for ${title}` : `Vote for ${title}`);

function showVote(id, { voted, count, duplicates = {} }) {
  // A revoke can also lower the counts of this Suggestion's Duplicates.
  for (const [dup, n] of Object.entries(duplicates)) {
    for (const vote of document.querySelectorAll(`vk-vote[data-suggestion="${dup}"]`)) vote.count = n;
    for (const el of document.querySelectorAll(`[data-votes-of="${dup}"]`)) el.textContent = String(n);
  }
  for (const form of document.querySelectorAll(`form[data-vote="${id}"]`)) {
    const vote = form.querySelector('vk-vote');
    const button = form.querySelector('button[name="vote"]');
    vote.voted = voted;
    vote.count = count;
    vote.setAttribute('label', VOTE_LABEL(form.dataset.title, voted));
    button.value = voted ? 'revoke' : 'up';
    button.textContent = String(count);
  }
  for (const n of document.querySelectorAll(`[data-votes-of="${id}"]`)) n.textContent = String(count);
}

if (!document.documentElement.dataset.votesBound) {
  document.documentElement.dataset.votesBound = '1';
  const pending = new Set();
  document.addEventListener('vk-vote', async (event) => {
    const form = event.target.closest?.('form[data-vote]');
    if (!form) return;
    event.preventDefault();
    const id = form.dataset.vote;
    const vote = form.querySelector('vk-vote');
    const before = { voted: vote.voted, count: vote.count };
    if (pending.has(id)) {
      // One request at a time: undo the element's own toggle.
      queueMicrotask(() => showVote(id, before));
      return;
    }
    pending.add(id);
    // The element toggles itself after this handler; mirror it everywhere.
    queueMicrotask(() => showVote(id, event.detail));
    try {
      const response = await fetch(form.action, {
        method: 'POST',
        headers: { Accept: 'application/json' },
        body: new URLSearchParams({ vote: event.detail.voted ? 'up' : 'revoke' }),
      });
      if (response.redirected) {
        // Signed out meanwhile: the server sent us to Sign in.
        window.location.assign(response.url);
        return;
      }
      if (!response.ok) throw new Error(`vote: ${response.status}`);
      showVote(id, await response.json());
    } catch (error) {
      console.warn(error);
      showVote(id, before);
    } finally {
      pending.delete(id);
    }
  });
}
