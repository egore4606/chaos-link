// The same drawn scene as on the website (chaos-link-web/src/Scene.tsx).
import { useCallback, useEffect, useRef, useState } from 'react'

// One-point perspective: both walls run towards (480, 345). `t` is 0 at the top of a wall and 1 at its foot.
const left = (x: number, t: number) => { const top = 175 - (250 - x) * .7, foot = 398 + (250 - x) * .72; return `${x},${(top + (foot - top) * t).toFixed(1)}` }
const right = (x: number, t: number) => { const top = 160 - (x - 710) * .75, foot = 398 + (x - 710) * .72; return `${x},${(top + (foot - top) * t).toFixed(1)}` }
type Wall = typeof left
const panel = (wall: Wall, x1: number, x2: number, t1: number, t2: number) => [wall(x1, t1), wall(x2, t1), wall(x2, t2), wall(x1, t2)].join(' ')

function World() {
  return <g className="world">
    <rect x="-500" y="-700" width="1960" height="1120" fill="url(#sky)"/>
    <circle cx="150" cy="-190" r="70" fill="#fff6c9"/>
    <g fill="#fff"><path d="M330 92c4-26 36-34 52-16 16-22 54-16 58 10 26-4 36 28 10 32H322c-24 0-20-28 8-26Z"/><path d="M560-150c4-26 36-34 52-16 16-22 54-16 58 10 26-4 36 28 10 32H552c-24 0-20-28 8-26Z" opacity=".9"/><path d="M60-330c6-36 50-46 72-22 22-30 74-22 80 14 36-6 50 38 14 44H48c-32 0-28-38 12-36Z" opacity=".8"/></g>
    {/* far town */}
    <path d="M200 400V214h54v-32h44v20h46v-46h30l14-22 14 22h26v60h60v-30h52v24h48v-50h60v44h120v196Z" fill="#e6c7a0"/>
    <path d="M374 156l14-22 14 22v60h-28Z" fill="#d2ab80"/>
    {/* palm */}
    <path d="M598 300c6-60 4-112-8-158l12-3c14 50 18 104 12 162Z" fill="#8a5a35"/>
    <g fill="#2f8f55"><path d="M594 142c-34-30-70-24-88 8 34-14 60-10 88-8Z"/><path d="M596 142c24-38 66-40 92-8-38-8-62 0-92 8Z"/><path d="M594 142c-30-4-60 22-60 58 18-30 38-42 60-58Z"/></g>
    <g fill="#237245"><path d="M596 142c34 0 62 24 60 62-16-32-36-46-60-62Z"/><path d="M596 144c-14-40 2-66 34-74-14 26-20 48-34 74Z"/></g>
    {/* end of the street with a passage */}
    <path fillRule="evenodd" d="M240 402V226h18v-16h26v16h26v-16h26v16h60v-28h170v28h56v-16h26v16h26v-16h26v16h20v176ZM412 402h122V302a61 58 0 0 0-122 0Z" fill="#dd9f5f"/>
    <path d="M396 198h170v10H396ZM240 250h470v7H240Z" fill="#c98645"/>
    <path d="M412 402V302a61 58 0 0 1 61-58c-28 8-45 30-45 60v98Z" fill="#a9662f"/>
    <path d="M428 402v-50h106v50Z" fill="#edcb92"/>
    <g fill="#7d4a27"><path d="M306 290h34v44h-34ZM600 284h38v48h-38Z"/></g><g fill="#2f7fa8"><path d="M294 288h12v48h-12ZM340 288h12v48h-12ZM588 282h12v52h-12ZM638 282h12v52h-12Z"/></g>
    {/* the opponent everybody was hoping to surprise */}
    <g className="rival"><path d="M494 402v-46c0-16 10-24 24-24s26 8 26 26v44Z" fill="#3d4a3a"/><path d="M494 362h50v14h-50Z" fill="#2a3329"/><path d="M503 318a16 17 0 0 1 32 0v8a16 14 0 0 1-32 0Z" fill="#2b2431"/><path d="M505 314h27v8h-27Z" fill="#e9b48c"/><circle cx="512" cy="318" r="2" fill="#1d1530"/><circle cx="524" cy="318" r="2" fill="#1d1530"/><path d="M466 352h44v7h-18l-3 9h-8l2-9h-17Z" fill="#241d30"/><path d="M534 402V302l26 24v76Z" fill="#dd9f5f"/></g>
    {/* ground */}
    <path d="M-500 940V398h1960v542Z" fill="url(#sand)"/>
    <path d="M250 398h150L250 940H-500Z" fill="#a9713c" opacity=".55"/>
    <g stroke="#c68c4b" strokeWidth="3" fill="none"><path d="M480 398v542M430 398 190 940M530 398l240 542M600 398l600 542M250 424h470M190 470h600M90 546h800M-60 660h1160"/></g>
    {/* walls */}
    <polygon points={panel(left, -500, 250, 0, 1)} fill="url(#shade)"/><polygon points={panel(left, -500, 250, .86, 1)} fill="#7c4726"/><polygon points={panel(left, -500, 250, 0, .05)} fill="#8f5530"/>
    <polygon points={panel(left, 104, 164, .28, .55)} fill="#3c2334"/><polygon points={panel(left, 84, 104, .27, .56)} fill="#1f6488"/><polygon points={panel(left, 164, 180, .28, .55)} fill="#1f6488"/>
    <polygon points={panel(left, -70, 40, .24, .55)} fill="#3c2334"/><polygon points={panel(left, -110, -70, .23, .56)} fill="#1f6488"/><polygon points={panel(left, 40, 66, .24, .55)} fill="#1f6488"/>
    <polygon points={panel(right, 710, 1460, 0, 1)} fill="url(#lit)"/><polygon points={panel(right, 710, 1460, .86, 1)} fill="#d08d4a"/><polygon points={panel(right, 710, 1460, 0, .05)} fill="#ffdf9f"/>
    <polygon points={panel(right, 770, 868, .42, 1)} fill="#96562c"/><polygon points={panel(right, 778, 814, .46, .98)} fill="#1f7f86"/><polygon points={panel(right, 820, 860, .46, .98)} fill="#2a969d"/><circle cx="826" cy="372" r="4" fill="#ffc81f"/>
    <g><polygon points={`${right(752, .32)} ${right(890, .27)} 838,302 706,322`} fill="#fff4dc"/>{[0, 2, 4].map(i => { const a = 752 + i * 27.600, b = a + 27.600, c = 706 + i * 26.400, d = c + 26.400; return <polygon key={i} points={`${right(a, .32 - i * .01)} ${right(b, .32 - (i + 1) * .01)} ${d},${322 - (i + 1) * 4} ${c},${322 - i * 4}`} fill="#ee3524"/> })}</g>
    <polygon points={panel(right, 930, 1010, .26, .54)} fill="#5d3422"/><polygon points={panel(right, 906, 930, .26, .55)} fill="#2a969d"/><polygon points={panel(right, 1010, 1046, .25, .55)} fill="#2a969d"/>
    {/* washing line */}
    <path d="M118 128Q470 236 836 74" stroke="#5a3a28" strokeWidth="2.500" fill="none"/>
    <path d="M250 163l50 12-6 54-50-12Z" fill="#ee3524"/><path d="M330 179l66 8-4 44-64-8Z" fill="#fff"/><path d="M640 148l16-5 6 58 14-4 4-60 14-5 8 74-52 14Z" fill="#2468f2"/>
    {/* crates and a barrel */}
    <path d="M150 560l200 14 40-40-150-10Z" fill="#7a4a22" opacity=".4"/>
    <path d="M168 424h128v132H168Z" fill="#c67d38"/><path d="M296 424l34-24v118l-34 38Z" fill="#8f5424"/><path d="M168 424l44-24h118l-34 24Z" fill="#eab065"/><path d="M180 436h104v108H180Zm10 10v88h84v-88Z" fill="#a3622b" fillRule="evenodd"/><path d="m190 534 84-88v16l-70 72Z" fill="#a3622b"/>
    <path d="M206 330h84v78h-84Z" fill="#d68d45"/><path d="m290 330 24-16v72l-24 22Z" fill="#96582a"/><path d="m206 330 30-16h78l-24 16Z" fill="#f1bd74"/><path d="M206 360h84v10h-84Z" fill="#a3622b"/>
    <path d="M664 408v74c0 22 74 22 74 0v-74Z" fill="#2468f2"/><path d="M714 420v78c14-2 24-8 24-16v-74Z" fill="#1747b0"/><ellipse cx="701" cy="408" rx="37" ry="11" fill="#6b9bff"/><path d="M664 438c0 18 74 18 74 0v9c0 18-74 18-74 0Z" fill="#1747b0"/>
  </g>
}
function Rifle() {
  return <g className="gun"><g transform="translate(588 372) rotate(31)">
    {/* sleeve and rear hand */}
    <path d="M330 118c36-12 78-4 96 26l150 130-90 120-150-190c-26-20-32-66-6-86Z" fill="#31508a"/><path d="M356 226l80-88 14 12-82 92Z" fill="#20386a"/>
    <path d="M308 92c30-14 78-4 84 28s-24 62-52 56-54-30-54-52 8-26 22-32Z" fill="#2b2431"/>
    {/* body, side towards the player */}
    <path d="M0 26h126v14H0Z" fill="#40384c"/><path d="M14 12h12v16H14Z" fill="#2b2431"/><path d="M-22 22H4v22h-26Z" fill="#2b2431"/>
    <path d="M84 8h70v12H84Z" fill="#5a5168"/>
    <path d="M112 14h126c6 0 10 6 10 12v36H124c-10 0-16-8-16-18Z" fill="#b8622a"/><path d="M110 46h138v16H124c-8 0-13-7-14-16Z" fill="#86421a"/><path d="M134 26h94v7h-94Z" fill="#7c3b16"/>
    <path d="M238 6h182l34 18v62H262l-24-20Z" fill="#40384c"/><path d="M238 6h182l34 18H238Z" fill="#6c627c"/><path d="M286 36h74v16h-74Z" fill="#211a2c"/><path d="M340 30h34v8h-34Z" fill="#9b91aa"/>
    <path d="M264 82h62c-4 50-24 92-64 124l-46-32c30-24 46-52 48-92Z" fill="#40384c"/><path d="M276 82h12c-2 48-20 84-52 110l-10-8c32-26 48-58 50-102Z" fill="#6c627c"/>
    <path d="M372 84h46l22 88h-46Z" fill="#86421a"/>
    <path d="M452 22h70l180 40v92L520 92h-68Z" fill="#b8622a"/><path d="M452 74h70l180 52v28L520 92h-68Z" fill="#86421a"/>
    <path d="M396-14h18V8h-18ZM214-6h14v14h-14Z" fill="#2b2431"/>
    {/* front hand */}
    <path d="M132 62c-8-18 6-32 20-28 8-10 24-8 28 2 12-6 26 0 26 12 14 0 20 12 14 24l30 60-62 52-44-66c-12-14-16-38-12-56Z" fill="#2b2431"/><path d="M172 170l78-50 200 260-120 100Z" fill="#31508a"/><path d="M168 160l70-46 14 20-70 48Z" fill="#20386a"/><path d="M152 34l8 30M180 36l6 28M206 48l2 20" stroke="#4d4358" strokeWidth="4" strokeLinecap="round" fill="none"/>
  </g></g>
}
function Knife() {
  return <g className="blade"><path d="M724 640l-40-130 84-52 190 90v120Z" fill="#31508a"/><path d="M684 510l84-52 16 28-90 54Z" fill="#20386a"/><path d="M640 446c10-30 60-46 96-30 30 14 48 44 34 70s-60 42-88 30-52-40-42-70Z" fill="#2b2431"/><path d="M650 470l-26-78 34-14 30 74Z" fill="#6c627c"/><path d="M596 396l72-28 6 16-72 28Z" fill="#40384c"/><path d="M614 386C590 320 570 250 578 170c40 44 66 116 76 200Z" fill="#dfe7ee"/><path d="M614 386C590 320 570 250 578 170c12 60 30 130 54 208Z" fill="#9fb0be"/><path d="M666 470c20-12 40-8 48 4M676 494c18-10 36-6 42 4" stroke="#4d4358" strokeWidth="5" strokeLinecap="round" fill="none"/></g>
}
function Pistol() {
  return <g className="sidearm"><g transform="translate(552 384) rotate(24)">
    <path d="M180 124l180 80-46 116-176-112Z" fill="#31508a"/><path d="M180 124l36 16-38 78-36-22Z" fill="#20386a"/>
    <path d="M0 16h196c8 0 14 6 14 14v32H18l-18-10Z" fill="#40384c"/><path d="M0 16h196l14 14H0Z" fill="#6c627c"/>
    <path d="M98 22h54v14H98Z" fill="#211a2c"/><path d="M16 4h12v14H16ZM176 4h14v14h-14Z" fill="#2b2431"/>
    <path d="M18 62h168v18H36l-18-8Z" fill="#2b2431"/><path d="M104 80h46v30h-46Z" fill="none" stroke="#2b2431" strokeWidth="10" strokeLinejoin="round"/>
    <path d="M148 76h54l22 104h-56Z" fill="#40384c"/>
    <path d="M138 92c16-14 58-16 74 4 14 18 14 54-6 74s-58 14-72-6-10-58 4-72Z" fill="#2b2431"/>
    <path d="M150 112h44M154 134h42M158 156h36" stroke="#4d4358" strokeWidth="5" strokeLinecap="round" fill="none"/>
  </g></g>
}
function Overlays({ effect }: { effect: string }) {
  return <>
    {effect === 'block_wasd' && <g className="caps">{[['W', 442, 380], ['A', 358, 464], ['S', 442, 464], ['D', 526, 464]].map(([key, x, y]) => <g key={key} transform={`translate(${x} ${y})`}><rect width="76" height="78" rx="14" fill="#8d84a0"/><rect width="76" height="66" rx="14" fill="#f6f2ff"/><text x="38" y="45" textAnchor="middle">{key}</text></g>)}<path d="M340 560 624 372" stroke="#ee3524" strokeWidth="18" strokeLinecap="round"/></g>}
    {effect === 'block_lmb' && <g className="caps"><rect x="410" y="352" width="140" height="206" rx="70" fill="#f6f2ff"/><path d="M476 352c-40 4-66 34-66 74v14h66Z" fill="#ee3524"/><path d="M410 440h140M480 352v88" stroke="#1d1530" strokeWidth="7"/><rect x="410" y="352" width="140" height="206" rx="70" fill="none" stroke="#1d1530" strokeWidth="7"/></g>}
    {effect === 'spam_lmb' && <g className="caps"><rect x="410" y="352" width="140" height="206" rx="70" fill="#f3efe6"/><path className="click" d="M476 352c-40 4-66 34-66 74v14h66Z" fill="#ee3524"/><path d="M410 440h140M480 352v88" stroke="#25203a" strokeWidth="7"/><rect x="410" y="352" width="140" height="206" rx="70" fill="none" stroke="#25203a" strokeWidth="7"/><g className="click" stroke="#e0b44c" strokeWidth="10" strokeLinecap="round"><path d="M376 376l22 14M396 328l18 22M440 306l4 28"/></g></g>}
    {effect === 'spam_rmb' && <g className="caps"><rect x="410" y="352" width="140" height="206" rx="70" fill="#f3efe6"/><path className="click" d="M484 352c40 4 66 34 66 74v14h-66Z" fill="#ee3524"/><path d="M410 440h140M480 352v88" stroke="#25203a" strokeWidth="7"/><rect x="410" y="352" width="140" height="206" rx="70" fill="none" stroke="#25203a" strokeWidth="7"/><g className="click" stroke="#e0b44c" strokeWidth="10" strokeLinecap="round"><path d="M584 376l-22 14M564 328l-18 22M520 306l-4 28"/></g></g>}
    {effect === 'silent_reload' && <g className="caps"><rect x="394" y="366" width="172" height="140" rx="22" fill="#f3efe6" stroke="#25203a" strokeWidth="7"/><path d="M424 416v40h28l40 30v-100l-40 30Z" fill="#25203a"/><path d="m508 416 34 40m0-40-34 40" stroke="#ee3524" strokeWidth="12" strokeLinecap="round"/></g>}
    {(effect === 'random_buy' || effect === 'special_buy') && <g className="buy-menu"><rect x="220" y="138" width="520" height="324" rx="18" fill="#25203a" stroke="#f3efe6" strokeWidth="6"/><text x="248" y="182" fontSize="30" fill="#7dff8a">$ 4200</text>{[0, 1, 2, 3, 4].map(col => [0, 1, 2, 3].map(row => <rect key={`${col}-${row}`} className={col === 3 && row === 1 ? 'pick' : undefined} x={246 + col * 96} y={202 + row * 60} width="84" height="48" rx="9" fill={col === 3 && row === 1 ? '#e0b44c' : '#3a3352'}/>))}<path d="M548 286h54v11h-20l-4 11h-10l3-11h-23Z" fill="#25203a"/></g>}
    {effect === 'grenade_feet' && <><g className="grenade"><ellipse cx="480" cy="500" rx="46" ry="52" fill="#4f6b3c"/><path d="M500 456c30 14 36 74 4 92 40-6 40-86-4-92Z" fill="#37502a"/><path d="M462 430h36v24h-36Z" fill="#2b2431"/><path d="M494 432c30-6 44 16 42 46" stroke="#9b91aa" strokeWidth="9" fill="none" strokeLinecap="round"/><circle cx="448" cy="436" r="13" fill="none" stroke="#ffc81f" strokeWidth="6"/></g>
      <g className="boom"><path d="M480 250l54 96 98-56-34 108 116 20-108 50 72 92-114-24-10 118-74-94-74 94-10-118-114 24 72-92-108-50 116-20-34-108 98 56Z" fill="#ee3524"/><path d="M480 326l34 62 62-34-22 66 72 14-68 30 44 58-70-16-6 74-46-60-46 60-6-74-70 16 44-58-68-30 72-14-22-66 62 34Z" fill="#ffc81f"/></g></>}
    {effect === 'swap_wasd' && <g className="caps">{[['S', 442, 380], ['D', 358, 464], ['W', 442, 464], ['A', 526, 464]].map(([key, x, y]) => <g key={key} transform={`translate(${x} ${y})`}><rect width="76" height="78" rx="14" fill="#8d84a0"/><rect width="76" height="66" rx="14" fill="#ffc81f"/><text x="38" y="45" textAnchor="middle">{key}</text></g>)}</g>}
    {effect === 'roach' && <g className="roach"><g transform="translate(480 330) scale(.62) translate(-256 -256)"><g fill="none" stroke="#3a1606" strokeWidth="13" strokeLinecap="round" strokeLinejoin="round"><path d="M170 200l-43-42-66-55M170 312l-3 42-26 54M235 200l20-48 20-62M235 312l-20 48-20 62M305 200l2-39 24-51M305 312l42 39 64 51"/><path d="M400 240Q440 194 496 172M400 272Q440 346 496 384" strokeWidth="6"/><path d="M118 236l-46-26M118 276l-46 26" strokeWidth="9"/></g><ellipse cx="236" cy="256" rx="140" ry="66" fill="#a85424" stroke="#3a1606" strokeWidth="8"/><path d="M98 256H300M300 196Q240 232 110 228M300 316Q240 280 110 284" fill="none" stroke="#3a1606" strokeWidth="5" opacity=".7"/><path d="M150 218Q210 200 270 214" fill="none" stroke="#f0a26a" strokeWidth="9" strokeLinecap="round" opacity=".7"/><ellipse cx="326" cy="256" rx="50" ry="60" fill="#8c3f17" stroke="#3a1606" strokeWidth="8"/><ellipse cx="318" cy="256" rx="22" ry="34" fill="#4a1d09"/><ellipse cx="380" cy="256" rx="28" ry="36" fill="#5b240b" stroke="#3a1606" strokeWidth="7"/><g fill="#fff"><circle cx="392" cy="236" r="11"/><circle cx="392" cy="276" r="11"/></g><circle cx="395" cy="236" r="5"/><circle cx="395" cy="276" r="5"/></g></g>}
    {effect === 'fake_ad' && <g className="advert"><rect x="180" y="130" width="600" height="380" rx="18" fill="#1d1530"/><path d="M196 146h568v288H196Z" fill="#7a1fd1"/><path d="M480 290 196 200v-54h40ZM480 290 330 146h90ZM480 290l30-144h90ZM480 290l190-144h94v30ZM480 290l284-20v80ZM480 290l284 130v14h-80ZM480 290l110 144H500ZM480 290l-60 144h-90ZM480 290 236 434h-40v-50ZM480 290 196 320v-60Z" fill="#ff5fa2"/><text x="480" y="262" textAnchor="middle" fontSize="72" fill="#ffc81f" stroke="#1d1530" strokeWidth="14" strokeLinejoin="round" paintOrder="stroke">ХЛАМ ДРОП</text><g stroke="#1d1530" strokeWidth="6" strokeLinejoin="round"><path d="M430 330h100l-10 92h-80Z" fill="#8a93a6"/><path d="M422 316h116v18H422Z" fill="#aab3c5"/><path d="M462 348l4 60M498 348l-4 60" strokeLinecap="round"/></g><g transform="rotate(-8 300 360)"><rect x="226" y="326" width="148" height="66" rx="12" fill="#ee3524" stroke="#1d1530" strokeWidth="6"/><text x="300" y="372" textAnchor="middle" fontSize="36" fill="#fff">146%</text></g><g transform="rotate(7 660 360)"><rect x="586" y="326" width="148" height="66" rx="12" fill="#2a969d" stroke="#1d1530" strokeWidth="6"/><text x="660" y="372" textAnchor="middle" fontSize="34" fill="#fff">0,03 ₽</text></g><text x="480" y="484" textAnchor="middle" fontSize="32" fill="#ffc81f">SPACE × 5</text></g>}
    {effect === 'keyhole' && <path className="keyhole" fillRule="evenodd" d="M-400-400H1360V1000H-400ZM480 236a84 84 0 0 0-40 158l-34 132h148l-34-132a84 84 0 0 0-40-158Z" fill="#07060b"/>}
    {effect === 'message' && <g className="note"><rect x="-10" y="-10" width="980" height="620" fill="#1d1929" opacity=".93"/><text x="480" y="350" textAnchor="middle" fontSize="150" fill="#f3ecdc">GG</text><text x="480" y="430" textAnchor="middle" fontSize="38" fill="#e0b44c">Max</text></g>}
    {effect === 'footsteps' && <g className="steps-behind">{[[430, 372, .5], [540, 412, .75], [410, 470, 1.1], [560, 540, 1.6]].map(([x, y, size], i) => <g key={i} style={{ animationDelay: `${i * .45}s` }}><g transform={`translate(${x} ${y}) scale(${size}) rotate(${i % 2 ? 8 : -8})`} fill="#1d1530"><ellipse cx="0" cy="-22" rx="19" ry="27"/><ellipse cx="0" cy="22" rx="14" ry="14"/></g></g>)}</g>}
    {effect === 'flash' && <rect className="white" x="-10" y="-10" width="980" height="620" fill="#fff"/>}
    {effect === 'screamer' && <g className="ghost"><path d="M250 640V270c0-130 100-220 230-220s230 90 230 220v370l-60-46-56 46-58-46-56 46-58-46-56 46-58-46Z" fill="#fff"/><path d="M620 96c60 40 90 100 90 174v370l-60-46-30 24Z" fill="#d6d0ea"/><ellipse cx="400" cy="250" rx="38" ry="52" fill="#1d1530"/><ellipse cx="560" cy="250" rx="38" ry="52" fill="#1d1530"/><circle cx="412" cy="232" r="12" fill="#fff"/><circle cx="572" cy="232" r="12" fill="#fff"/><ellipse cx="480" cy="410" rx="62" ry="84" fill="#1d1530"/><path d="M430 452c20-26 80-26 100 0-12 28-30 42-50 42s-38-14-50-42Z" fill="#ee3524"/></g>}
  </>
}

/** The effect being shown and a counter that restarts its animation. */
export type Hit = { id: string; n: number }
export function useHit() {
  const [hit, setHit] = useState<Hit>({ id: '', n: 0 })
  const timer = useRef(0)
  useEffect(() => () => window.clearTimeout(timer.current), [])
  const play = useCallback((id: string) => {
    window.clearTimeout(timer.current)
    setHit(old => ({ id, n: old.n + 1 }))
    timer.current = window.setTimeout(() => setHit(old => ({ id: '', n: old.n })), 2600)
  }, [])
  return [hit, play] as const
}
/** What the player sees. Drawn here, so nothing in it touches a real game. */
export function Scene({ hit, caption, label }: { hit: Hit; caption: string; label: string }) {
  return <div className="scene">
    <svg key={hit.n} className={hit.id && 'fx-' + hit.id} viewBox="0 0 960 600" preserveAspectRatio="xMidYMid slice" role="img" aria-label={label}>
      <defs>
        <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset=".25" stopColor="#2f9be8"/><stop offset="1" stopColor="#bfe8f7"/></linearGradient>
        <linearGradient id="sand" x1="0" y1="0" x2="0" y2="1"><stop stopColor="#f0cd90"/><stop offset=".5" stopColor="#dca763"/></linearGradient>
        <linearGradient id="shade"><stop stopColor="#8a4f2e"/><stop offset="1" stopColor="#b87443"/></linearGradient>
        <linearGradient id="lit"><stop stopColor="#f3bd74"/><stop offset=".5" stopColor="#f9cf8c"/></linearGradient>
      </defs>
      <g transform="translate(-38 18)"><World/></g><Rifle/>{hit.id === 'knife' && <Knife/>}{hit.id === 'pistol' && <Pistol/>}
      <g className="aim" stroke="#1d1530" strokeWidth="7" strokeLinecap="round"><path d="M480 320v-18m0 60v18m-20-39h-18m59 0h18"/><path d="M480 320v-18m0 60v18m-20-39h-18m59 0h18" stroke="#7dff8a" strokeWidth="3.500"/></g>
      <Overlays effect={hit.id}/>
      <g className="hud"><rect x="24" y="536" width="126" height="44" rx="12"/><path d="M48 548h9v9h9v9h-9v9h-9v-9h-9v-9h9Z" transform="translate(-1 -3)" fill="#7dff8a"/><text x="82" y="567" textLength="54" lengthAdjust="spacingAndGlyphs">100</text></g>
    </svg>
    {caption && <p className="story" aria-live="polite">{caption}</p>}
  </div>
}
