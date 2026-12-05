// Chat enhancements. The pages work without this file: it shows times in
// the reader's time zone and refreshes regions marked `data-live` (the
// newest page of a room, the chat feeds) every `data-refresh` seconds.

const time = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
const longDay = new Intl.DateTimeFormat('en-GB', { weekday: 'long', day: 'numeric', month: 'long' });
const longDayYear = new Intl.DateTimeFormat('en-GB', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });

const dayKey = (d) => `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;

function dayLabel(d) {
  const today = new Date();
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (dayKey(d) === dayKey(today)) return 'Today';
  if (dayKey(d) === dayKey(yesterday)) return 'Yesterday';
  return (d.getFullYear() === today.getFullYear() ? longDay : longDayYear).format(d);
}

function localize(root) {
  for (const log of root.querySelectorAll('.chat-log__in')) {
    let previous = null;
    for (const message of log.querySelectorAll(':scope > vk-room-message[datetime]')) {
      const at = new Date(message.getAttribute('datetime'));
      if (Number.isNaN(at.getTime())) continue;
      message.setAttribute('time', time.format(at));
      if (previous === null || dayKey(previous) !== dayKey(at)) {
        message.setAttribute('day', dayLabel(at));
        message.removeAttribute('continuation');
      } else {
        message.removeAttribute('day');
      }
      previous = at;
    }
  }
  for (const message of root.querySelectorAll('.chat-thread vk-room-message[datetime]')) {
    message.setAttribute('time', time.format(new Date(message.getAttribute('datetime'))));
  }
  for (const stamp of root.querySelectorAll('time.feed__time[datetime]')) {
    stamp.textContent = time.format(new Date(stamp.dateTime));
  }
}

async function refresh(region) {
  if (document.hidden) return;
  let html;
  try {
    const response = await fetch(location.href, { credentials: 'same-origin', headers: { Accept: 'text/html' } });
    if (!response.ok) return;
    html = await response.text();
  } catch {
    return;
  }
  const fresh = new DOMParser().parseFromString(html, 'text/html').getElementById(region.id);
  if (!fresh) {
    // The rooms finished loading: the page now looks different.
    if (region.id === 'chat-wait') location.reload();
    return;
  }
  if (fresh.innerHTML === region.dataset.last) return;
  const firstFetch = region.dataset.last === undefined;
  region.dataset.last = fresh.innerHTML;
  if (firstFetch && region.id !== 'chat-wait') {
    // The server's copy may differ only in what localize() changed.
    const probe = fresh.cloneNode(true);
    localize(probe);
    if (probe.innerHTML === region.innerHTML) return;
  }
  // In a column-reverse log, scrollTop 0 is the newest message.
  const following = Math.abs(region.scrollTop) < 48;
  region.innerHTML = fresh.innerHTML;
  localize(region);
  if (following) region.scrollTop = 0;
}

localize(document);
for (const region of document.querySelectorAll('[data-live][data-refresh]')) {
  const seconds = Math.max(5, Number(region.dataset.refresh) || 30);
  setInterval(() => refresh(region), seconds * 1000);
}
document.addEventListener('visibilitychange', () => {
  if (document.hidden) return;
  for (const region of document.querySelectorAll('[data-live][data-refresh]')) refresh(region);
});
