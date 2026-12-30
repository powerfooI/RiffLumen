const $ = selector => document.querySelector(selector);
const languages = document.querySelectorAll('[data-en]');
const labels = document.querySelectorAll('[data-label]');
const guide = 'https://github.com/powerfooI/RiffLumen/blob/v0.4.0/docs/desktop-guide';
const description = $('meta[name=description]');
const originalDescription = description.content;
const english = () => document.documentElement.lang === 'en';
const text = (zh, en) => english() ? en : zh;

for (const node of languages) node.dataset.zh = node.textContent;
for (const node of labels) node.dataset.zhLabel = node.getAttribute('aria-label');

const views = document.querySelectorAll('[data-view]');
const screenImage = $('#screen');
const zoom = $('#zoom');

function showView(button) {
  for (const item of views) {
    item.setAttribute('aria-pressed', item === button);
    $('#' + item.dataset.view).hidden = item !== button;
  }
  const file = 'assets/' + text('zh', 'en') + '-' + button.dataset.view + '.webp';
  screenImage.src = file;
  screenImage.alt = 'RiffLumen · ' + button.textContent;
  $('#preview').href = file;
}

for (const button of views) {
  button.addEventListener('click', () => showView(button));
}

$('#preview').addEventListener('click', event => {
  if (!zoom.showModal) return;
  event.preventDefault();
  $('#zoom img').src = screenImage.src;
  $('#zoom img').alt = screenImage.alt;
  zoom.showModal();
  zoom.scrollLeft = 0;
});
zoom.addEventListener('click', () => zoom.close());

function changeLanguage(lang) {
  document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN';
  document.title = text('RiffLumen · macOS 吉他与贝斯效果器', 'RiffLumen · Guitar & Bass Effects for macOS');
  description.content = text(originalDescription, 'Download RiffLumen 0.4.0 for Apple Silicon. Explore guitar and bass preset packs, compare two tones on one take and resume your last practice session.');
  for (const node of languages) node.textContent = text(node.dataset.zh, node.dataset.en);
  for (const node of labels) node.setAttribute('aria-label', text(node.dataset.zhLabel, node.dataset.label));
  for (const link of document.querySelectorAll('.guide')) link.href = guide + text('.zh-CN.md', '.md');
  $('#language span').lang = text('en', 'zh-CN');
  showView($('.choices [aria-pressed=true]'));
  document.dispatchEvent(new Event('site-language-change'));
}

function preferredLanguage() {
  const explicit = new URL(location.href).searchParams.get('lang');
  if (explicit === 'zh' || explicit === 'en') return explicit;
  try {
    const saved = localStorage.getItem('rifflumen-lang');
    if (saved === 'zh' || saved === 'en') return saved;
  } catch {
    // Browser privacy settings can disable storage.
  }
  const primary = navigator.languages?.[0] || navigator.language;
  return /^zh(?:-|$)/i.test(primary) ? 'zh' : 'en';
}

changeLanguage(preferredLanguage());
window.addEventListener('languagechange', () => changeLanguage(preferredLanguage()));
$('#language').addEventListener('click', () => {
  const lang = text('en', 'zh');
  changeLanguage(lang);
  try { localStorage.setItem('rifflumen-lang', lang); } catch {}
  const url = new URL(location.href);
  url.searchParams.set('lang', lang);
  history.replaceState(null, '', url);
});

const menu = $('#menu');
const links = $('#links');
function setMenu(open) {
  menu.setAttribute('aria-expanded', open);
  links.classList.toggle('open', open);
}
menu.addEventListener('click', () => setMenu(!links.classList.contains('open')));
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) setMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && links.classList.contains('open')) {
    setMenu(false);
    menu.focus();
  }
});
document.addEventListener('focusin', event => {
  if (!event.target.closest('header')) setMenu(false);
});

let resetCopy;
$('#copy').addEventListener('click', async () => {
  const code = $('code');
  const status = $('#copy span');
  try {
    await navigator.clipboard.writeText(code.textContent);
    status.textContent = text('已复制', 'Copied');
  } catch {
    const range = document.createRange();
    range.selectNodeContents(code);
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    status.textContent = text('已选中，请手动复制', 'Selected · copy manually');
  }
  clearTimeout(resetCopy);
  resetCopy = setTimeout(() => { status.textContent = text('复制', 'Copy'); }, 2400);
});
