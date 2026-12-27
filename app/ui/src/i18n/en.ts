import type { EffectId, RoomStep, UpdateChannel, UpdateFailure, GrenadeTimings } from '../types'

type Pair = readonly [title: string, text: string]

export interface Dictionary {
  loading: string
  tabs: Record<'room' | 'effects' | 'journal' | 'settings', string>
  stopAll: string
  stopAllHint: string
  cancel: string
  hide: string
  failed: string
  consent: { title: string; items: Pair[]; stop: string; stopText: string; accept: string }
  status: {
    stopped: string; stoppedText: string; starting: string; steps: Record<RoomStep, string>; online: string; alone: string
    guests(n: number): string; paused: string; pausedText: string; reconnecting: string; attempt(n: number): string; error: string
    pill: Record<'stopped' | 'starting' | 'online' | 'paused' | 'reconnecting' | 'error', string>
  }
  room: {
    open: string; retry: string; close: string; closing: string; pause: string; resume: string; code: string; password: string
    copy: string; copied: string; copyNote: string; newPassword: string; newPasswordTitle: string; phone: string; phoneTitle: string; phoneText: string
    phoneCopy: string; phoneChange: string; phoneClose: string; newPasswordText: string; steps: Pair[]
  }
  errors: Record<string, Pair> & { unknown: Pair }
  guests: {
    title: string; empty: string; idle: string; last(effect: string, ago: string): string; mute: string; block: string
    unblock: string; blockedFor(time: string): string; blocked: string; gone: string; you: string; youNote: string
  }
  feed: string
  groups: Record<'move' | 'weapon' | 'screen', string>
  effects: {
    names: Record<EffectId, string>; about: Record<EffectId, string>; off: string; every(time: string): string; noBreak: string
    wait(time: string): string; active: string; allowed: string; cooldown: string; duration: string; test: string; testHint: string
    testing(n: number): string; testCancel: string; scene: string; less: string; more: string; images(n: number): string
    sounds(n: number): string; imagesNote: string; soundsNote: string; noMedia: string; openFolder: string; chooseFolder: string
    ownAd: string; ownAdNote: string
    timings: string; timingsNote(total: string): string; milliseconds: string; resetTimings: string; steps: Record<keyof GrenadeTimings, string>
    buyTitle: string; buyCount: string; buyAll: string; buySelected(n: number, total: number): string; buyOne: string; buyNote: string
    buyColumns: readonly [string, string, string, string, string]
    buyEquipment: readonly [string, string, string, string]
    buyGrenades: readonly [string, string, string, string, string]
  }
  journal: {
    title: string; note: string; clear: string; empty: string; you: string; test: string; hotkey: string; paused: string
    resumed: string; blockedForever(name: string): string; blockedFor(name: string, time: string): string; unblocked(name: string): string
    sent: string; done: string; failed: string
    reasons: Record<'cancelled' | 'noGame' | 'noFocus' | 'elevated' | 'fullscreen' | 'timeout' | 'refused', string>
  }
  settings: {
    launch: string; startWithWindows: string; startWithWindowsNote: string; autoStartRoom: string; autoStartRoomNote: string
    closeToTray: string; closeToTrayNote: string; emergency: string; emergencyNote: string; changeHotkey: string; pressHotkey: string
    hotkeyRule: string; language: string; updates: string; checkUpdates: string; checkUpdatesNote: string; checkNow: string
    channel: string; channelNote: Record<UpdateChannel, string>; stable: string; beta: string; checkFailed: string
    checking: string; upToDate: string; data: string; diagnostics: string; diagnosticsNote: string; save: string
    saved(path: string): string; deleteAll: string; deleteAllNote: string; delete: string; deleteTitle: string; deleteText: string
    deleteConfirm: string; version(v: string): string
  }
  notices: {
    elevated: string; elevatedOther: string; elevatedText: string; fullscreen: string; fullscreenText: string; restart: string; hotkey: string; hotkeyText(keys: string): string
    chooseHotkey: string; corrupt: string; corruptText(files: string): string; update(v: string): string; updateText: string; updateInstall: string; downloading(percent: number): string; downloadingText: string; installing: string; installingText: string; updateFailed: string; updateFailures: Record<UpdateFailure, string>; byHand: string
    updateBeta(v: string): string; updateBetaText: string; backToStable(v: string): string; backToStableText: string
    download: string; migration: string; migrationText(images: number, sounds: number): string; migrate: string; migrateOnly: string
    skip: string; migrating: string; migrated: string; migrationFailed: string
  }
  closing: { title: string; text: string; tray: string; quit: string }
  time: { seconds(n: number): string; minutes(n: number): string; hours(n: number): string; ago(time: string): string; now: string }
}

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`

export const en: Dictionary = {
  loading: 'Opening…',
  tabs: { room: 'Room', effects: 'Effects', journal: 'Log', settings: 'Settings' },
  stopAll: 'Stop all',
  stopAllHint: 'Release every key and pause the room',
  cancel: 'Cancel',
  hide: 'Hide',
  failed: 'That did not work.',

  consent: {
    title: 'First, the deal',
    items: [
      ['Friends get your keyboard', 'Anyone with the link presses keys and moves the mouse on this computer. Only give it to people you know.'],
      ['Expect flashes and loud sounds', 'If bright light is a problem for you, turn off “White flash” and “Jumpscare” on the Effects tab before opening the room.'],
      ['Play private matches', 'The app presses keys through Windows. It reads your keys from the CS2 settings, but never changes the game’s files or touches its memory. Still, the anti-cheat decides, and nobody can promise for it.'],
    ],
    stop: 'Too much fun?',
    stopText: 'This shortcut releases every key, clears the screen and pauses the room. It works on top of the game.',
    accept: 'Got it, let’s go',
  },

  status: {
    stopped: 'The room is closed',
    stoppedText: 'Friends can join once you open it.',
    starting: 'Opening the room',
    steps: {
      starting_server: 'Starting the room on this computer.',
      starting_tunnel: 'Building a tunnel so friends can reach you.',
      registering_room: 'Getting the room’s address on the website.',
      reconnecting_tunnel: 'Building a new tunnel.',
      re_registering_room: 'Putting the room back on the website.',
    },
    online: 'The room is open',
    alone: 'Nobody here yet. Send your friends the link.',
    guests: n => `${count(n, 'friend', 'friends')} connected.`,
    paused: 'Paused',
    pausedText: 'Friends are still in the room, but their buttons do nothing.',
    reconnecting: 'Connection lost',
    attempt: n => `Attempt ${n}. The link stays the same.`,
    error: 'The room did not open',
    pill: { stopped: 'Closed', starting: 'Opening', online: 'Open', paused: 'Paused', reconnecting: 'Offline', error: 'Error' },
  },
  room: {
    open: 'Open the room',
    retry: 'Try again',
    close: 'Close the room',
    closing: 'Closing…',
    pause: 'Pause',
    resume: 'Resume',
    code: 'Room code',
    password: 'Password',
    copy: 'Copy the link',
    copied: 'Copied',
    copyNote: 'The link already contains the code and the password. Friends only enter a name.',
    phone: 'Control from your phone',
    phoneTitle: 'Your phone as a remote',
    phoneText: 'Point the camera at the code. The room opens with the host’s rights: pause, blocks and button settings without leaving the game. Do not show this code to friends.',
    phoneCopy: 'Copy the link',
    phoneChange: 'Make a new one',
    phoneClose: 'Done',
    newPassword: 'New password',
    newPasswordTitle: 'Change the password?',
    newPasswordText: 'The old link stops working and everyone in the room is disconnected. You will have to send the new one.',
    steps: [
      ['Open the room', 'It takes about ten seconds.'],
      ['Send the link to friends', 'It opens right on their phones, nothing to install.'],
      ['Start CS2', 'Your friends will take it from there.'],
    ],
  },
  errors: {
    cloudflared_missing: ['The file cloudflared.exe is missing.', 'An antivirus probably removed it. Install Chaos Link again.'],
    invalid_directory_url: ['The website address in the settings is wrong.', '“Delete all data” on the Settings tab fixes this.'],
    invalid_directory_secret: ['The room key is damaged.', '“Delete all data” on the Settings tab fixes this.'],
    server_bind_failed: ['Windows did not let the room start on this computer.', 'Check whether an antivirus is in the way and try again.'],
    tunnel_spawn_failed: ['cloudflared.exe did not start.', 'Check whether your antivirus blocked it.'],
    update_required: ['This version of Chaos Link is too old.', 'Update it. There is no need to remove the old one.'],
    unknown: ['Something went wrong.', 'Check your internet connection and try again.'],
  },
  guests: {
    title: 'In the room',
    empty: 'People who follow the link show up here.',
    idle: 'Nothing pressed yet',
    last: (effect, ago) => `${effect}, ${ago}`,
    mute: 'Mute 30 s',
    block: 'Block',
    unblock: 'Unblock',
    blockedFor: time => `Blocked for ${time}`,
    blocked: 'Blocked',
    gone: 'Blocked and gone',
    you: 'Your phone',
    youNote: 'Controls the room',
  },
  feed: 'What is going on',

  groups: { move: 'Movement', weapon: 'Weapon', screen: 'Screen and pranks' },
  effects: {
    names: {
      jump: 'Jump', hold_ctrl: 'Crouch', block_wasd: 'Block WASD', reload: 'Reload', silent_reload: 'Silent reload', knife: 'Pull out the knife',
      pistol: 'Pull out the pistol', drop_weapon: 'Drop the weapon', random_buy: 'Random buy', special_buy: 'Special buy', block_lmb: 'Hold left click',
      spam_lmb: 'Spam left click', spam_rmb: 'Spam right click', grenade_feet: 'Grenade at your feet', mouse_jerk: 'Jerk the aim',
      flash: 'White flash', screamer: 'Jumpscare', swap_wasd: 'Drunk legs', fake_ad: 'Junk ad', roach: 'Cockroach',
      keyhole: 'Keyhole', message: 'Message', footsteps: 'Footsteps behind you',
    },
    about: {
      jump: 'The character jumps, even while you are aiming.',
      hold_ctrl: 'Ctrl is held down and you stay crouched. Your own Ctrl does nothing meanwhile.',
      block_wasd: 'No walking. Looking around in fear is allowed.',
      reload: 'Usually a second before you meet an enemy.',
      silent_reload: 'Forces CS2’s slow silent reload: for several seconds you can neither shoot nor change weapons.',
      knife: 'Your weapon becomes a knife. Needs CS2 to be running.',
      pistol: 'Your weapon becomes a pistol. Needs CS2 to be running.',
      drop_weapon: 'First takes your main weapon (or pistol if you have none) and drops it at your feet. Holding a knife no longer saves it.',
      random_buy: 'Opens the buy menu and buys something random from what you allowed. Works only in the buy zone during buy time.',
      special_buy: 'A friend picks up to 8 items and the app buys them. Works only in the buy zone during buy time. Trying it on yourself buys armor and a flash.',
      block_lmb: 'The left mouse button is held and will not let go.',
      spam_lmb: 'The left mouse button clicks very fast by itself.',
      spam_rmb: 'The right mouse button clicks very fast by itself.',
      grenade_feet: 'Takes a grenade, looks down and throws it. Keyboard and mouse are off until it explodes; only the emergency stop works.',
      mouse_jerk: 'The mouse yanks your view to the side.',
      flash: 'The whole screen turns white.',
      screamer: 'A random picture and sound. Seven are already in the folders, and you can add your own.',
      swap_wasd: 'Forward becomes back, left becomes right.',
      fake_ad: 'A shouting banner in the middle of a fight. Press Space five times to close it.',
      roach: 'Runs around the screen and gets in the way of your crosshair.',
      keyhole: 'The whole screen is black except around the crosshair.',
      message: 'A friend types a short text and it fills your screen.',
      footsteps: 'Steps from behind, left or right, nearer and farther. Nobody is there, it is only a sound.',
    },
    off: 'Off',
    every: time => `Every ${time}`,
    noBreak: 'No break',
    wait: time => `${time} left`,
    active: 'Running now',
    allowed: 'Friends can press it',
    cooldown: 'Break between presses',
    duration: 'How long it lasts',
    test: 'Try it on yourself',
    testHint: 'It really happens in 3 seconds. Switch to the game in time.',
    testing: n => `Happens in ${n}`,
    testCancel: 'Never mind',
    scene: 'A drawn first-person view that shows the effect',
    less: 'Less',
    more: 'More',
    images: n => count(n, 'picture', 'pictures'),
    sounds: n => count(n, 'sound', 'sounds'),
    imagesNote: 'PNG, JPG, GIF, WebP, BMP',
    soundsNote: 'WAV, MP3, OGG',
    noMedia: 'While the picture folder is empty, the screen shows a red exclamation mark.',
    ownAd: 'Your own ad',
    ownAdNote: 'Put a picture and a sound in the folder to show those.',
    timings: 'Timing',
    timingsNote: total => `${total} s in total. 1000 ms are one second.`,
    milliseconds: 'ms',
    resetTimings: 'Reset timing',
    steps: {
      keyMs: 'Hold the key 4',
      drawMs: 'Grenade drawn → look down',
      lookMs: 'Turning the view down',
      crouchMs: 'Looked down → crouch',
      aimMs: 'Crouched → right button',
      throwMs: 'Hold the right button',
      standMs: 'Thrown → stand up',
      releaseMs: 'Stood up → control is back',
    },
    openFolder: 'Open',
    chooseFolder: 'Other folder',
    buyTitle: 'What to buy',
    buyCount: 'Items per press',
    buyAll: 'All',
    buySelected: (n, total) => n === total ? 'Anything from the buy menu' : `${n} of ${total} picked`,
    buyOne: 'One item — bought every time',
    buyNote: 'Pistols, mid-tier and rifles follow the numbers in your loadout. If only one item is left on, it will be bought every time.',
    buyColumns: ['Equipment', 'Pistols', 'Mid-tier', 'Rifles', 'Grenades'],
    buyEquipment: ['Armor', 'Armor & helm', 'Zeus', 'Defuse kit'],
    buyGrenades: ['Flash', 'Smoke', 'HE', 'Molotov', 'Decoy'],
  },

  journal: {
    title: 'Log',
    note: 'The last 500 events since the app started.',
    clear: 'Clear',
    empty: 'Quiet so far. You will see who pressed what, and when.',
    you: 'You',
    test: 'Test',
    hotkey: 'Shortcut',
    paused: 'stopped all effects',
    resumed: 'the room works again',
    blockedForever: name => `${name}: blocked`,
    blockedFor: (name, time) => `${name}: muted for ${time}`,
    unblocked: name => `${name}: unblocked`,
    sent: 'Running',
    done: 'Worked',
    failed: 'Did not work',
    reasons: {
      cancelled: 'stopped',
      noGame: 'CS2 is not running',
      noFocus: 'could not switch to CS2',
      elevated: 'the game runs as administrator',
      fullscreen: 'the game is in exclusive fullscreen',
      timeout: 'took too long',
      refused: 'Windows refused the key press',
    },
  },

  settings: {
    launch: 'Startup',
    startWithWindows: 'Start with Windows',
    startWithWindowsNote: 'No window, just an icon by the clock.',
    autoStartRoom: 'Open the room right away',
    autoStartRoomNote: 'Friends can join as soon as the app starts.',
    closeToTray: 'Stay by the clock when the window closes',
    closeToTrayNote: 'The room keeps running and the window’s memory goes to the game.',
    emergency: 'Emergency stop',
    emergencyNote: 'Works on top of the game and releases every key.',
    changeHotkey: 'Change',
    pressHotkey: 'Press the new shortcut',
    hotkeyRule: 'Use Ctrl, Alt or Shift plus one more key. Esc cancels.',
    language: 'Language',
    updates: 'Updates',
    checkUpdates: 'Check once a day',
    checkUpdatesNote: 'The app asks GitHub for the latest version number. A new version is downloaded only after you press Update.',
    channel: 'Which versions to offer',
    channelNote: { stable: 'Tested versions for everybody.', beta: 'New features before others get them. Betas may have faults.' },
    stable: 'Stable',
    beta: 'Beta',
    checkFailed: 'Could not ask for new versions. Check the internet connection and try again.',
    checkNow: 'Check now',
    checking: 'Checking…',
    upToDate: 'You have the latest version.',
    data: 'Data',
    diagnostics: 'Report for support',
    diagnosticsNote: 'An archive with logs. Passwords and the room key are cut out.',
    save: 'Save',
    saved: path => `Saved: ${path}`,
    deleteAll: 'Delete all data',
    deleteAllNote: 'Settings, the room key, logs and jumpscare files.',
    delete: 'Delete',
    deleteTitle: 'Delete all data?',
    deleteText: 'The room closes, and your settings, room key, logs, and the jumpscare pictures and sounds in the app’s own folders are gone for good. Then Chaos Link quits. To remove the app itself, use Windows Settings.',
    deleteConfirm: 'Delete forever',
    version: v => `Chaos Link ${v}`,
  },

  notices: {
    elevated: 'CS2 runs as administrator',
    elevatedOther: 'The active program runs as administrator',
    elevatedText: 'Windows blocks key presses from normal programs there. The best fix is to close Steam and start it normally, then nobody needs special rights. If that is impossible, restart Chaos Link as administrator.',
    fullscreen: 'CS2 owns the whole screen',
    fullscreenText: 'Windows shows nothing on top of it. The flash, jumpscare, ad and message minimize the game for a few seconds, the cockroach and the keyhole do not work. Choose “Fullscreen Windowed” in the CS2 video settings and everything appears on top of the game.',
    restart: 'Restart',
    hotkey: 'The emergency stop does not work',
    hotkeyText: keys => `Another program already uses ${keys}.`,
    chooseHotkey: 'Choose another',
    corrupt: 'A data file was damaged',
    corruptText: files => `We started fresh. The old file is still there: ${files}`,
    update: v => `Version ${v} is out`,
    updateText: 'Chaos Link downloads it, closes for a moment and opens again. Your settings stay, and an open room comes back.',
    updateInstall: 'Update',
    downloading: percent => `Downloading, ${percent}%`,
    downloadingText: 'You can keep playing. After the download Chaos Link closes for a moment and opens again.',
    installing: 'Installing',
    installingText: 'Chaos Link closes now and opens again by itself.',
    updateFailed: 'The update did not work',
    updateFailures: {
      network: 'The download broke off. Check your internet connection and try again.',
      damaged: 'The file arrived damaged, so it was not started. Try again.',
      disk: 'The file could not be saved. Is there enough space on the disk?',
      blocked: 'Windows or your antivirus did not let the installer start. Try again or download it by hand.',
    },
    byHand: 'Download by hand',
    updateBeta: v => `Beta ${v} is ready`,
    updateBetaText: 'A test version: it has new features and may have faults. Chaos Link downloads it, closes for a moment and opens again. Your settings stay.',
    backToStable: v => `The stable version is ${v}`,
    backToStableText: 'You have a beta. You can go back to the stable version, Chaos Link installs it for you. Your settings stay.',
    download: 'Download',
    migration: 'Found an older Chaos Link',
    migrationText: (images, sounds) => `We will move the room code, the password and the jumpscare files (pictures: ${images}, sounds: ${sounds}). The old version is removed only after everything is copied.`,
    migrate: 'Move and remove the old one',
    migrateOnly: 'Only move',
    skip: 'Do not move',
    migrating: 'Moving files…',
    migrated: 'Everything was moved',
    migrationFailed: 'Moving failed, the old files are untouched',
  },

  closing: {
    title: 'Close the window or the app?',
    text: 'The app can stay as an icon by the clock, so the room keeps working while you play. We will remember your choice; you can change it in the settings.',
    tray: 'Stay by the clock',
    quit: 'Quit the app',
  },

  time: {
    seconds: n => `${n} s`,
    minutes: n => `${n} min`,
    hours: n => `${n} h`,
    ago: time => `${time} ago`,
    now: 'just now',
  },
}
