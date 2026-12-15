// Draw the print once. Each ribbon interpolates between two contour lines.
const find = selector => document.querySelector(selector)
function draw(parent, tag, attributes) {
  const element = document.createElementNS('http://www.w3.org/2000/svg', tag)
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, value)
  parent.append(element)
  return element
}

for (let y = 105; y < 325; y += 11) {
  draw(find('#rays'), 'path', {d: `M210 ${y}h300`, 'stroke-width': (y - 100) / 21})
}

function ribbon(color, top, bottom, marker) {
  const group = draw(find('#waves'), 'g', {stroke:color})
  const curve = points => 'M' + points.slice(0,2).join(' ') + ' C' + points.slice(2).join(' ')
  const reverse = []
  for (let i = bottom.length - 4; i >= 0; i -= 2) reverse.push(bottom[i], bottom[i+1])
  draw(group, 'path', {d:curve(top) + ' C' + reverse.join(' ') + ' Z', fill:'var(--paper)'})
  for (let i = 0; i <= 22; i++) {
    const points = top.map((v, k) => v + (bottom[k] - v) * i / 22)
    draw(group, 'path', {d:curve(points), 'stroke-width':1.3})
  }
  draw(group, 'circle', {cx:marker[0],cy:marker[1],r:8,fill:color,stroke:'var(--paper)','stroke-width':3})
}
ribbon('#b94420',
  [20,219, 170,65, 277,399, 449,250, 515,193, 588,172, 644,204],
  [20,219, 160,220, 277,393, 449,308, 515,275, 580,199, 644,204], [446,253])
ribbon('#1a5d56',
  [8,287, 145,346, 174,119, 356,234, 477,311, 544,347, 654,240],
  [8,287, 168,461, 253,176, 356,276, 477,394, 554,401, 654,240], [356,234])
ribbon('#482b1d',
  [42,336, 184,230, 223,409, 396,318, 486,271, 554,201, 621,307],
  [42,336, 165,276, 252,480, 396,365, 486,293, 554,231, 621,307], [396,318])

// Studio's usage.csv and rates.json, in cents for exact price arithmetic.
const usage = {
  Sonnet: [[83,820],[126,1420],[97,1023],[162,1841],[174,2040],[43,500],[71,750]],
  Codex: [[52,605],[82,981],[41,520],[110,1258],[99,1095],[63,850],[80,911]]
}
const rates = {Sonnet:9, Codex:10}
// Keep both models on the same scale, with headroom above the highest bar.
const scaleCents = 2200
const days = ['Mon','Tue','Wed','Thu','Fri','Sat','Sun']
const money = cents => '$' + (cents / 100).toFixed(2)
let model = 'Sonnet'
let day = 0
const bars = days.map((name, index) => {
  const button = document.createElement('button')
  button.innerHTML = `<span class="bars"><i></i><i></i></span><span class="day">${name}</span>`
  button.onclick = () => {
    day = index
    render()
  }
  find('#chart').append(button)
  return button
})
const models = document.querySelectorAll('.switch button')
for (const button of models) {
  button.onclick = () => {
    model = button.textContent
    render()
  }
}
function render() {
  for (const button of models) button.setAttribute('aria-pressed', button.textContent === model)
  const rate = rates[model]
  let total = 0, quoted = 0
  usage[model].forEach(([requests, cost], i) => {
    const estimate = requests * rate
    total += cost
    quoted += estimate
    const button = bars[i]
    button.setAttribute('aria-pressed', i === day)
    button.setAttribute('aria-label', `${days[i]} recorded ${money(cost)}, quoted ${money(estimate)}`)
    const [actual, plan] = button.querySelectorAll('i')
    actual.style.height = 100 * cost / scaleCents + '%'
    plan.style.height = 100 * estimate / scaleCents + '%'
  })
  find('#paid').textContent = money(total)
  find('#quote').textContent = money(quoted)
  find('#weekly').textContent = `Save ${money(total - quoted)} this week.`
  const [requests, cost] = usage[model][day]
  find('#selection').textContent = days[day] + ' · ' + model
  find('#usage').textContent = `${requests} requests · ${money(cost)}`
  find('#rate').textContent = money(rate) + ' / request'
  find('#math').textContent = `${requests} × ${money(rate)} = ${money(requests * rate)}`
  find('#savings').textContent = money(cost - requests * rate)
}
render()
find('.demo').hidden = false

const frame = find('#studio .frame')
const shot = new Image()
shot.loading = 'lazy'
frame.append(shot)
for (const scene of document.querySelectorAll('.scenes details')) {
  const link = scene.querySelector('a')
  function showScene() {
    if (!scene.open) return
    frame.href = link.href
    shot.src = link.href
    shot.alt = scene.dataset.alt
    find('#studio figure').hidden = false
  }
  scene.ontoggle = showScene
  showScene()
  link.hidden = true
}
const dialog = find('dialog')
frame.onclick = event => {
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
  event.preventDefault()
  const full = new Image()
  full.src = shot.src
  full.alt = shot.alt
  find('.media').replaceChildren(full)
  dialog.showModal()
}
dialog.onclick = () => dialog.close()
const copy = find('.command button')
copy.hidden = false
copy.onclick = async () => {
  try {
    await navigator.clipboard.writeText(find('.command code').textContent)
    copy.textContent = 'Copied'
  } catch {
    window.getSelection().selectAllChildren(find('.command code'))
    copy.textContent = 'Selected'
  }
}
