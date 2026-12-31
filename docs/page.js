const player = document.querySelector(".player");
const frame = player.querySelector(".frame");
const timeline = player.querySelector(".timeline");
const playhead = player.querySelector(".playhead");
const moments = [...player.querySelectorAll("button")];
const length = Number(timeline.dataset.length);
const file = (moment) => `images/${moment.dataset.picture}.webp`;

function show(moment) {
  for (const other of moments) other.setAttribute("aria-pressed", other === moment);
  const [time, name] = [moment.querySelector("time"), moment.lastElementChild];
  frame.src = file(moment);
  frame.alt = `${name.textContent} at ${time.textContent} in a recorded game`;
  playhead.style.left = `${(moment.dataset.at / length) * 100}%`;
}

for (const moment of moments) {
  const pin = document.createElement("i");
  pin.className = "pin";
  pin.style.left = `${(moment.dataset.at / length) * 100}%`;
  timeline.append(pin);
  moment.addEventListener("click", () => show(moment));
}

timeline.addEventListener("click", (event) => {
  const box = timeline.getBoundingClientRect();
  const at = ((event.clientX - box.left) / box.width) * length;
  const away = (moment) => Math.abs(moment.dataset.at - at);
  show(moments.reduce((near, moment) => (away(moment) < away(near) ? moment : near)));
});

addEventListener("load", () => {
  for (const moment of moments) new Image().src = file(moment);
});
