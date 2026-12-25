const audio = $('#audio');
const play = $('#play');
const preset = $('#preset');
const dry = $('#dry');
const wet = $('#wet');
const mute = $('#mute');
const gain = $('#gain');
const seek = $('#seek');
const wave = $('canvas');
const ctx = wave.getContext('2d');
const takes = document.querySelectorAll('[data-take]');
let take = $('.takes [aria-pressed=true]');
let duration = Number(take.dataset.seconds);
let clip = preset.value;
let position = 0;
let pendingSeek = false;
let animation;
let peaks;

// Each reading represents 25 ms of audio, measured after encoding.
fetch('audio/waveforms.json').then(result => result.json()).then(data => {
  peaks = data;
  draw();
}).catch(() => { wave.hidden = true; seek.style.opacity = 1; });

function draw() {
  const levels = peaks?.[take.dataset.take]?.[clip];
  if (!levels) return;
  const w = wave.clientWidth;
  const h = wave.clientHeight;
  const columns = Math.min(levels.length, Math.floor(w / 4));
  const progress = position / duration;
  ctx.clearRect(0, 0, w, h);
  for (let i = 0; i < columns; i++) {
    const start = Math.floor(i * levels.length / columns);
    const end = Math.floor((i + 1) * levels.length / columns);
    let sum = 0;
    for (let j = start; j < end; j++) sum += levels[j];
    const level = (sum / (end - start) / 100) ** 1.45;
    const height = Math.max(3, level * (h - 2));
    const played = i / columns < progress;
    ctx.fillStyle = played ? '#fff0d9' : 'rgba(255, 173, 70, ' + (.52 + .48 * level) + ')';
    ctx.fillRect(Math.round(i * w / columns), (h - height) / 2, 2.35, height);
  }
  if (position > 0 && position < duration) {
    ctx.fillStyle = '#fff';
    ctx.fillRect(w * progress - 1, 0, 2, h);
  }
}

new ResizeObserver(() => {
  const scale = window.devicePixelRatio || 1;
  wave.width = wave.clientWidth * scale;
  wave.height = wave.clientHeight * scale;
  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  draw();
}).observe(wave);

function formatTime(seconds) {
  return Math.floor(seconds / 60) + ':' + String(Math.floor(seconds % 60)).padStart(2, '0');
}

function updateTransport() {
  if (!pendingSeek) position = Math.min(audio.currentTime, duration);
  seek.value = position;
  $('#elapsed').textContent = formatTime(position);
  draw();
}

function animate() {
  updateTransport();
  if (!audio.paused) animation = requestAnimationFrame(animate);
}

function updateButtons() {
  const playing = !audio.paused;
  play.classList.toggle('playing', playing);
  play.setAttribute('aria-label', playing ? text('暂停', 'Pause') : text('播放', 'Play'));
  const silent = audio.muted || gain.valueAsNumber === 0;
  $('#mute use').setAttribute('href', silent ? '#silent' : '#speaker');
  mute.setAttribute('aria-label', silent ? text('取消静音', 'Unmute') : text('静音', 'Mute'));
  dry.title = text('原声', 'Dry input');
  wet.title = text('效果音', 'Wet signal');
  gain.style.setProperty('--level', (silent ? 0 : gain.value) + '%');
}

function startAudio() {
  $('#play-error').hidden = true;
  if (audio.error) audio.load();
  audio.play().catch(error => {
    if (error.name !== 'AbortError') $('#play-error').hidden = false;
    updateButtons();
  });
}

function chooseClip(name, nextTake = take) {
  if (clip === name && nextTake === take) return;
  const resume = !audio.paused;
  if (nextTake !== take) {
    take.setAttribute('aria-pressed', 'false');
    take = nextTake;
    take.setAttribute('aria-pressed', 'true');
    $('#source').href = take.dataset.source;
    $('#instrument').textContent = take.dataset.instrument;
    duration = Number(take.dataset.seconds);
    seek.max = duration;
    $('#duration').textContent = formatTime(duration);
    position = 0;
  } else if (!pendingSeek && audio.readyState > 0) {
    // Dry and all presets share a timeline, even across rapid successive changes.
    position = Math.min(audio.currentTime, duration);
  }
  clip = name;
  dry.setAttribute('aria-pressed', name === 'dry');
  wet.setAttribute('aria-pressed', name !== 'dry');
  $('#play-error').hidden = true;
  pendingSeek = true;
  audio.src = 'audio/' + take.dataset.take + '/' + name + '.mp3';
  updateTransport();
  if (resume) startAudio();
}

for (const button of takes) {
  button.addEventListener('click', () => chooseClip(clip, button));
}

audio.addEventListener('loadedmetadata', () => {
  if (pendingSeek) audio.currentTime = position;
  pendingSeek = false;
});
audio.addEventListener('play', () => {
  updateButtons();
  cancelAnimationFrame(animation);
  animate();
});
audio.addEventListener('pause', () => {
  cancelAnimationFrame(animation);
  updateTransport();
  updateButtons();
});
audio.addEventListener('ended', () => {
  audio.currentTime = 0;
  updateTransport();
});
play.addEventListener('click', () => audio.paused ? startAudio() : audio.pause());
seek.addEventListener('input', () => {
  position = seek.valueAsNumber;
  pendingSeek = audio.readyState === 0;
  if (!pendingSeek) audio.currentTime = position;
  updateTransport();
});
dry.addEventListener('click', () => chooseClip('dry'));
wet.addEventListener('click', () => chooseClip(preset.value));
gain.addEventListener('input', () => {
  audio.muted = false;
  audio.volume = gain.valueAsNumber / 100;
  updateButtons();
});
mute.addEventListener('click', () => {
  if (gain.valueAsNumber === 0) {
    gain.value = 70;
    audio.volume = .7;
    audio.muted = false;
  } else {
    audio.muted = !audio.muted;
  }
  updateButtons();
});
audio.volume = gain.valueAsNumber / 100;
document.addEventListener('site-language-change', updateButtons);
updateButtons();

// Keep focus on the combobox while browsing. Only a confirmed choice changes the audio.
function setupPresetPicker() {
  const picker = $('.preset');
  const panel = $('.preset-panel');
  const list = $('#preset-options');
  const options = Array.from(list.children);
  let selected = options.findIndex(option => option.dataset.clip === preset.value);
  let active = selected;
  let query = '';
  let lastKey = 0;

  function select(index) {
    options[selected].setAttribute('aria-selected', 'false');
    selected = index;
    const option = options[index];
    option.setAttribute('aria-selected', 'true');
    preset.value = option.dataset.clip;
    $('#preset-name').textContent = option.querySelector('b').textContent;
    $('#preset-count').textContent = String(index + 1).padStart(2, '0') + ' / ' + options.length;
    chooseClip(preset.value);
  }

  function highlight(index, keyboard = true) {
    options[active].classList.remove('highlight');
    active = index;
    const option = options[active];
    option.classList.toggle('highlight', keyboard);
    preset.setAttribute('aria-activedescendant', option.id);
    const row = option.getBoundingClientRect();
    const box = list.getBoundingClientRect();
    if (row.top < box.top) list.scrollTop += row.top - box.top;
    if (row.bottom > box.bottom) list.scrollTop += row.bottom - box.bottom;
  }

  function positionPanel() {
    if (panel.hidden) return;
    const anchor = panel.offsetParent.getBoundingClientRect();
    const above = anchor.top - Math.max(0, $('header').getBoundingClientRect().bottom);
    const below = innerHeight - anchor.bottom;
    panel.classList.toggle('above', above > below);
    panel.style.maxHeight = Math.max(100, Math.max(above, below) - 18) + 'px';
  }

  function open() {
    preset.focus({ preventScroll: true });
    preset.setAttribute('aria-expanded', 'true');
    panel.hidden = false;
    positionPanel();
    highlight(selected, false);
  }

  function close() {
    panel.hidden = true;
    preset.setAttribute('aria-expanded', 'false');
    preset.removeAttribute('aria-activedescendant');
    query = '';
  }

  options.forEach((option, index) => {
    option.id = 'preset-' + option.dataset.clip;
    option.addEventListener('click', () => {
      select(index);
      close();
      preset.focus({ preventScroll: true });
    });
  });
  select(selected);
  preset.addEventListener('click', () => panel.hidden ? open() : close());
  preset.addEventListener('keydown', event => {
    const key = event.key;
    if (event.metaKey || event.ctrlKey) return;
    if (key === 'Tab') return close();
    if (key === 'Escape' && !panel.hidden) {
      event.preventDefault();
      close();
      return;
    }
    if (key === 'Enter' || key === ' ') {
      event.preventDefault();
      if (panel.hidden) open();
      else {
        select(active);
        close();
      }
      return;
    }
    const letter = /^[a-z]$/i.test(key);
    if (!letter && !['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(key)) return;
    event.preventDefault();
    if (panel.hidden) open();
    if (letter) {
      const now = performance.now();
      query = (now - lastKey < 650 ? query : '') + key.toUpperCase();
      lastKey = now;
      const index = options.findIndex(o => o.querySelector('b').textContent.startsWith(query));
      if (index !== -1) highlight(index);
    } else {
      query = '';
      const last = options.length - 1;
      if (key === 'Home') highlight(0);
      if (key === 'End') highlight(last);
      if (key === 'ArrowUp') highlight(Math.max(0, active - 1));
      if (key === 'ArrowDown') highlight(Math.min(last, active + 1));
    }
  });

  // A pointer press on a list item must not blur the trigger before its click.
  panel.addEventListener('mousedown', event => event.preventDefault());
  document.addEventListener('pointerdown', event => {
    if (!panel.hidden && !picker.contains(event.target)) close();
  });
  document.addEventListener('focusin', event => {
    if (!panel.hidden && !picker.contains(event.target)) close();
  });
  window.addEventListener('resize', positionPanel);
  window.addEventListener('scroll', () => {
    if (panel.hidden) return;
    const rect = preset.getBoundingClientRect();
    if (rect.bottom <= 0 || rect.top >= innerHeight) close();
    else positionPanel();
  }, { passive: true });
}
setupPresetPicker();
