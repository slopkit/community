// Enhancements for the Comments under a Suggestion. Every form works
// without this file: Reply is a link that renders the form in place
// (?reply=<id>#form), and a score posts and comes back to the Comment.
// Here, Reply opens the same form inline and a score is sent with fetch.

const template = document.getElementById('reply-template');

function openReply(link) {
  const id = link.dataset.reply;
  const comment = document.getElementById(`comment-${id}`);
  if (!comment || !template) return false;
  const actions = link.closest('[slot="actions"]');
  if (!actions) return false;
  const open = actions.querySelector(':scope > .creply');
  if (open) {
    // A second click closes an untouched form, else focuses it.
    const field = open.querySelector('textarea');
    if (field && !field.value.trim()) open.remove();
    else field?.focus();
    return true;
  }
  const wrap = document.createElement('div');
  wrap.className = 'creply';
  wrap.append(template.content.cloneNode(true));
  const form = wrap.querySelector('form');
  form.removeAttribute('id');
  form.action = `${location.pathname}?reply=${id}#form`;
  form.querySelector('input[name="parent"]').value = id;
  const field = form.querySelector('textarea');
  const label = form.querySelector('label[for]');
  field.id = `c-reply-${id}`;
  label?.setAttribute('for', field.id);
  const who = link.getAttribute('aria-label')?.replace(/^Reply to /, '');
  if (who) label.textContent = `Reply to ${who}`;
  const cancel = form.querySelector('[data-reply-cancel]');
  if (cancel) cancel.href = `#comment-${id}`;
  actions.append(wrap);
  requestAnimationFrame(() => field.focus());
  return true;
}

document.addEventListener('click', (event) => {
  const link = event.target.closest?.('a[data-reply]');
  if (link && template && !event.metaKey && !event.ctrlKey && !event.shiftKey) {
    if (openReply(link)) event.preventDefault();
    return;
  }
  const cancel = event.target.closest?.('a[data-reply-cancel]');
  const inline = cancel?.closest('.creply');
  if (inline && !inline.querySelector('form[id="form"]')) {
    event.preventDefault();
    const reply = inline.closest('[slot="actions"]')?.querySelector('a[data-reply]');
    inline.remove();
    reply?.focus();
  }
});

// Scores: keep the page, send the vote, then take the server's numbers.
document.addEventListener('vk-score', async (event) => {
  const score = event.target;
  const form = score.closest('form[method="post"]');
  if (!form) return;
  event.preventDefault();
  const before = { score: score.getAttribute('score'), value: score.getAttribute('value') };
  const body = new URLSearchParams({ score: event.detail.value ?? 'none' });
  try {
    const response = await fetch(form.action, {
      method: 'POST',
      body,
      headers: { accept: 'application/json' },
      credentials: 'same-origin',
    });
    if (response.redirected || !response.ok) throw new Error(String(response.status));
    const state = await response.json();
    score.setAttribute('score', String(state.score));
    if (state.value) score.setAttribute('value', state.value);
    else score.removeAttribute('value');
    // Keep the native buttons right for a later post without this file.
    for (const button of score.querySelectorAll('button[name="score"]')) {
      const dir = button.slot;
      button.value = state.value === dir ? 'none' : dir;
    }
  } catch {
    score.setAttribute('score', before.score ?? '0');
    if (before.value) score.setAttribute('value', before.value);
    else score.removeAttribute('value');
    // Let the server answer in full (sign in again, an error page).
    const input = Object.assign(document.createElement('input'), {
      type: 'hidden', name: 'score', value: body.get('score'),
    });
    form.append(input);
    form.submit();
  }
});

// A reply form rendered in place (no JS on the way here) gets focus.
if (location.hash === '#form') {
  document.querySelector('#form textarea')?.focus();
}
