// Quick checks before vk-markdown-editor uploads an image, so a Member
// hears at once that a file is too big or a post has too many images. The
// hub checks everything again (src/upload.rs); these only save a round trip.
// The editor already refuses types outside its `accept` list.

const UPLOAD_PATH = /\/uploads\/[0-9a-f-]{36}\.(?:png|jpg|webp|gif)/g;
const PLACEHOLDER = /!\[Uploading [^\]]*…\]\(\)/g;

document.addEventListener('vk-upload', (event) => {
  const editor = event.target;
  if (editor?.localName !== 'vk-markdown-editor') return;
  const { file, reject } = event.detail;
  const maxBytes = Number(editor.dataset.maxBytes) || 5 * 1024 * 1024;
  const maxImages = Number(editor.dataset.maxImages) || 10;
  if (file.size > maxBytes) {
    reject(`Images can be up to ${Math.round(maxBytes / (1024 * 1024))} MB.`);
    return;
  }
  // The placeholder for this file is already in the text.
  const text = editor.value || '';
  const posted = new Set(text.match(UPLOAD_PATH) || []).size;
  const uploading = (text.match(PLACEHOLDER) || []).length;
  if (posted + uploading > maxImages) {
    reject(`Use at most ${maxImages} images in one post.`);
  }
});
