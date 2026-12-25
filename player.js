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
const duration = Number(seek.max);
let clip = preset.value;
let position = 0;
let pendingSeek = false;
let animation;
let peaks;

// Each clip has 360 RMS readings at 25 ms intervals, calculated after encoding.
fetch('audio/peaks.json').then(result => result.json()).then(data => {
  peaks = data;
  draw();
}).catch(() => { wave.hidden = true; seek.style.opacity = 1; });

function draw() {
  const levels = peaks?.[clip];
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

function updateTransport() {
  if (!pendingSeek) position = Math.min(audio.currentTime, duration);
  seek.value = position;
  $('#elapsed').textContent = '0:0' + Math.floor(position);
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

function chooseClip(name) {
  if (clip === name) return;
  const resume = !audio.paused;
  clip = name;
  dry.setAttribute('aria-pressed', name === 'dry');
  wet.setAttribute('aria-pressed', name !== 'dry');
  pendingSeek = true;
  audio.src = 'audio/' + name + '.mp3';
  if (resume) startAudio();
  draw();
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
preset.addEventListener('change', () => chooseClip(preset.value));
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
document.addEventListener('languagechange', updateButtons);
updateButtons();
