# Протокол WebSocket

Клиенты подключаются по адресам:

```text
/ws?room=K7M2&role=controller&name=Egor
/ws?room=K7M2&role=agent&name=Gaming-PC
```

Первое сообщение должно прийти в течение пяти секунд. Оно авторизует соединение,
не добавляя секрет в журналы доступа reverse proxy:

```json
{ "type": "auth", "token": "friend-access" }
```

Сообщения контроллера:

```json
{ "type": "trigger", "effectId": "reload" }
{ "type": "ping", "clientTime": 1785935600000 }
```

Сообщения администратора:

```json
{ "type": "pause", "paused": true }
{ "type": "blockUser", "targetClientId": "...", "blockSeconds": 30 }
{ "type": "blockUser", "targetClientId": "...", "blockSeconds": -1 }
{ "type": "blockUser", "targetClientId": "...", "blockSeconds": 0 }
{ "type": "setCooldown", "effectId": "reload", "cooldownSeconds": 15 }
```

Сообщения агента:

```json
{ "type": "ack", "eventId": "...", "status": "executed", "detail": null }
{ "type": "ping", "clientTime": 1785935600000 }
```

Каждый принятый запуск получает уникальный `eventId`, серверное значение
`nextAvailableAt` и значение `executeAt`. Изменение комнаты защищено блокировкой,
поэтому два одновременных запроса контроллеров не могут оба запустить один эффект.
`blockSeconds` равен `30` для временной блокировки, `-1` для блокировки до ручного
снятия и `0` для разблокировки. Кулдаун может принимать значения от 0 до 3600 секунд.

## Общий сайт

После появления туннеля сервер комнаты регистрирует его на сайте `ChaosLink:DirectoryUrl`:

- `POST /api/rooms` с `Authorization: Bearer <DirectorySecret>` и JSON `tunnelUrl`, `localRoom`. Сайт запрашивает через этот туннель `/.well-known/chaos-link` и сверяет `proof` — SHA-256 от строки `chaos-link-proof:` и секрета. Поэтому чужой туннель зарегистрировать нельзя.
- `PATCH /api/rooms/<код>` раз в 45 секунд продлевает запись. Без продления она исчезает через две минуты.
- `DELETE /api/rooms/<код>` убирает комнату при остановке программы.

Код комнаты на сайте вычисляется из секрета и не меняется после перезапуска. Приглашение выглядит как
`https://chaos.egore4606.eu/join#room=<код>&key=<пароль друзей>`. Часть после `#` браузер на сервер не отправляет.

## Ограничения подключений

- `Origin` должен совпадать с адресом комнаты или общего сайта. Клиенты без `Origin` допускаются.
- После 10 неверных паролей за минуту адрес получает отказ `Too many attempts`.
- Блокировка гостя действует на имя и IP-адрес (для IPv6 — на сеть /64). Соседи по одной сети блокируются вместе.
- Сообщение не больше 16 КБ, до 60 гостей, при слишком частых сообщениях приходит ошибка `too_fast`.
- При смене `ControllerToken` гости отключаются с причиной `Password changed`.
