# AXIOM Workstation V1.0 — Отчёт для Opus

**Дата:** 2026-05-05  
**Подготовил:** Sonnet 4.6  
**Кому:** Claude Opus (следующая сессия)  
**Контекст:** Проект реализуется втроём — chrnv (архитектор/владелец), Sonnet (исполнитель сессий), Opus (будущий исполнитель или ревьюер).

---

## 1. Что такое Workstation и зачем он нужен

**AXIOM Engine** — локальная когнитивная система. Движок (`axiom-runtime`, `axiom-agent`) запускается как процесс и работает тик-циклом. До этой работы единственным интерфейсом был CLI (`axiom-cli`).

**Workstation** — графический рабочий стол оператора. Он подключается к движку через WebSocket, получает события и снапшоты, отправляет команды. Это не встроенный UI движка — это отдельное приложение, которое наблюдает и управляет.

**Три новых crate-а:**

|Crate|Роль|
|---|---|
|`axiom-protocol`|Общие типы: команды, события, снапшоты. Используется обеими сторонами. Сериализация через `postcard` (бинарно).|
|`axiom-broadcasting`|WebSocket-сервер на стороне движка. Принимает клиентов, фильтрует события по подписке, пересылает. Пока не подключён к реальному Engine — отдельный crate.|
|`axiom-workstation`|Клиентское приложение на `iced 0.13`. Подключается к `axiom-broadcasting`.|

Движок (`axiom-agent`) и `axiom-broadcasting` **ещё не соединены** — это намеренно отложено в `BRD-TD-07` (циклическая зависимость, решается через `axiom-node`).

---

## 2. Что реализовано

### Stage 0: scaffold
Созданы три пустых crate, добавлены в workspace, проверена компиляция. Ничего интересного.

### Stage 1: axiom-protocol (1026 строк)

Полная система типов:

- `EngineCommand` — 14 вариантов: `SubmitText`, `GetConfigSchema`, `GetConfigSection`, `UpdateConfigField`, `ForceSleep`, `ForceWake`, `StartAdapter`, `CancelAdapter`, `ListAdapters`, `RunBench`, `GetDomainDetail`, `GetSystemSnapshot`, `Disconnect`, `Ping`
- `EngineEvent` — 14 вариантов: `FrameCrystallized`, `FrameReactivated`, `FramePromoted`, `GuardianVeto`, `DomainActivity`, `SleepStarted`, `SleepEnded`, `AdapterStarted/Progress/Finished`, `BenchStarted/Progress/Finished`, `Alert`, `EngineShuttingDown`
- `EngineMessage` / `ClientMessage` — handshake-пара (Hello/Bye)
- `SystemSnapshot` — полный снапшот состояния движка
- `ConfigSchema` / `ConfigSection` / `ConfigField` — иерархия для schema-driven конфиг UI
- `BenchSpec`, `BenchResults`, `AdapterInfo`, `AdapterProgress`
- 41 round-trip тест через postcard

**Важная деталь:** `GetConfig` из исходной спеки переименован в `GetConfigSchema` / `GetConfigSection` / `UpdateConfigField` — так правильнее архитектурно (C2 correction).

### Stage 2: axiom-broadcasting (778 строк)

WebSocket-сервер:

- `BroadcastServer::bind()` + `BroadcastHandle` (clone-able send side)
- Per-client tokio task, бинарный postcard handshake
- Subscription filter: `event_category` битовые флаги + `tick % tick_event_interval`
- Command channel: клиент → Engine через `mpsc::unbounded_channel`
- Heartbeat: сервер посылает Ping каждые `heartbeat_interval`, ждёт Pong до `pong_timeout`
- `build_system_snapshot()` — собирает `SystemSnapshot` из `BroadcastSnapshot` (пока с нулями — BRD-TD-05)
- 6 интеграционных тестов

### Stage 3: базовая инфраструктура workstation

- `settings.rs`: `UiSettings { engine_address: String }`, TOML-персистенция через `dirs`
- `app.rs`: `WorkstationApp`, `ConnectionState` (4 состояния), `Message` (6 вариантов), iced update/view/subscription
- `connection.rs`: `ws_subscription()` → `iced::Subscription`, `run_session()` с handshake и reconnect backoff `[1, 2, 5, 10, 30]` сек

**Ключевое открытие (E1):** `iced::subscription::channel` не существует в iced 0.13. Правильный путь: `iced::stream::channel(size, async_closure)` + `iced::Subscription::run_with_id(id, stream)`.

### Stage 4: Multi-window, tabs, System Map (canvas)

**Ключевое открытие (E2):** `iced::application` не поддерживает разные `view` по `window::Id`. Нужен `iced::daemon` с сигнатурой `fn view(&self, id: window::Id) -> Element`.

Что реализовано:

- Переход на `iced::daemon`
- Главное окно (main) + detached окна (новые `window::open`)
- `TabKind` — 8 вкладок
- Tab-bar + detach/re-attach логика (но **кнопки для detach в UI нет** — WS4-TD-01)
- `System Map` — canvas с мандалой ASHTI: 3 кольца, 8 секторов, домены вокруг, пульсация (~30fps через `iced::time::every(33ms)`). Canvas и time::every требуют явных `features = ["canvas", "tokio"]` в Cargo.toml (E9).

**Что НЕ реализовано из спеки (WS4-TD-03):**

- ASHTI sector fill (заливка активного сектора)
- Flow lines между доменами (подсветка при DomainActivity)
- Alert ring при vetoes > 0

### Stage 5: Configuration tab

Schema-driven двухпанельный UI:

- Левая панель: дерево секций с depth-indent
- Правая панель: поля по `ConfigFieldType` (Bool→checkbox, String/Integer/Float/Duration→text_input, Enum→button row)
- Pending-индикатор (`●` в label), Apply/Discard кнопки
- "Workstation"-секция (локальная, не из Engine) — поле `engine_address`
- Bidirectional WS: `cmd_tx/cmd_rx` канал внутри subscription, `CommandSenderReady` message
- При подключении автоматически отправляет `GetConfigSchema`

**Ключевое открытие (E3):** `build_section_list` не может быть локальным в view-функции из-за lifetime iced. Секции перенесены в `ConfigurationState.sections`, пересобираются через `rebuild_sections()`.

### Stage 6: Conversation tab

- Лента сообщений: `You` / `System` с цветами по kind
- Timestamp UTC HH:MM:SS (без chrono — через `SystemTime::UNIX_EPOCH + secs % 86400`)
- Selector целевого домена: 8 кнопок (EXEC/SHDW/CODX/MAP/PROB/LOGI/DREM/ETHI)
- Submit по Enter и по кнопке, защита от двойного submit
- Корреляция с `FrameCrystallized/FrameReactivated` в течение 5 сек после отправки

**НЕ реализовано:** multi-line text_editor + Ctrl+Enter (WS6-TD-01). Используется однострочный `text_input`.

### Stage 7: Patterns + Dream State

**Patterns:**

- Sparklines L1-L8 через Unicode block chars `▁▂▃▄▅▆▇█` в monospace
- 4 типа событий в ленте: `● кристаллизация / ↻ реактивация / ⊗ veto / ↑ промоция`
- `format_ago()`: "just now" / "Xs ago" / "Xm ago"

**Dream State:**

- Текущее состояние крупно (WAKE/DREAMING/...) с цветом
- Force sleep с inline-подтверждением
- Wake up кнопка в DREAMING
- Fatigue sparkline из history

**НЕ реализовано:** Syntactic S1-S8 sparklines — данных нет в протоколе, `FrameWeaverStats` не содержит `syntactic_layer_activations` (WS7-TD-01).

**Открытие (E6):** `Element` в iced 0.13 не имеет метода `.width()` — нужен `container(elem).width(N)`.

### Stage 8: Files + Benchmarks

**Files:**

- При подключении → `ListAdapters` → заполняется список адаптеров
- Выбор адаптера кнопками, path input, Start/Cancel
- Cancel с inline-confirm
- История импортов (max 50)

**Benchmarks:**

- Прогресс текущего бенча
- История результатов с форматированием ns→µs→ms

**НЕ реализовано:**

- `EngineCommand::RunBench` отсутствует в протоколе (WS8-TD-02). `Message::BenchRun` существует, но является no-op с комментарием `// Deferred: RunBench не добавлен в протокол`
- Нативный файловый пикер `rfd` — кнопки Browse нет (WS8-TD-01)

**Открытие (E7):** В условном `if` тип `Element<'a, Message>` не выводится из-за параметра `Theme`. Нужна явная аннотация.

### Stage 9: Welcome + общие компоненты

- `AppPhase`: `Welcome` / `Main`
- Welcome screen с 4 состояниями по ConnectionState
- `WsConnected` в Welcome → переход в Main
- Alert overlay через `iced::widget::stack!`, auto-dismiss 10s
- Clickable connection indicator → панель с engine address/version/uptime
- Keyboard shortcuts: Ctrl+1–8 (вкладки), Ctrl+, (Config), Ctrl+S (Apply), Ctrl+Z (Discard)
- **Закрыт WS5-TD-01:** hot-reload адреса через `subscription_key: u64` + кортеж `(address, key)` как ID

**Открытие (E4):** `iced::keyboard::on_key_press` принимает `fn` pointer (хешируемый), не замыкание. Решение: module-level `fn keyboard_shortcut(key: Key, mods: Modifiers) -> Option<Message>`.

**Открытие (E5):** `run_with_id(address)` не перезапускается при той же строке — subscription нужен новый ID. Решено через `subscription_key`.

**НЕ реализовано:**

- MenuBar — в iced 0.13 нет нативного widget (WS9-TD-01)
- Welcome fade-in анимация (WS9-TD-02)
- DetachTab кнопка в UI — зависит от MenuBar (WS9-TD-03)

### Stage 10: Live Field (3D canvas)

534-строчный canvas с орбитальной камерой:

- Сферические координаты (azimuth, elevation, distance)
- Простое перспективное проецирование: матрица вращения Ry(-az)·Rx(-el), деление на -fz
- Drag → `LiveFieldCameraRotate`, scroll → `LiveFieldCameraZoom`
- `mouse_interaction: Grab/Grabbing`
- Боковая панель: список доменов, статы, 4 display-toggle (connections/anchors/highlight/labels)

**Ключевой протокол-gap (E8 / WS10-TD-01):** `DomainSnapshot` не содержит индивидуальных позиций токенов. Только `token_count: u32` и `layer_activations: [u8; 8]`. Решение: **процедурная визуализация** через детерминированный LCG по `(domain_id, index)`. Позиции в сфере радиуса [0.3, 1.0], слой назначается по весам `layer_activations`. Визуально правдоподобно, но не отражает реальное состояние памяти.

Layer color coding: 8 цветов (синий→пурпурный) по layer index.

### Stage 11: финальная валидация

- `cargo clippy --workspace --all-targets -- -D warnings` → 0 ошибок
- `cargo test --workspace` → 0 ошибок
- `cargo fmt --all`
- README + errata файл + WORKPLAN закрыт

Clippy выявил каскадные ошибки во всех crate-ах (аксиом-runtime, аксиом-agent, аксиом-domain, аксиом-bench) — они накопились за время работы над Workstation и ранее не были видны из-за compilation errors в зависимостях. Исправления чисто механические (is_multiple_of, field_reassign_with_default, items_after_test_module и т.д.), логика не менялась.

---

## 3. Что не получилось / реализовано иначе

|#|Планировалось|Реальность|Почему|
|---|---|---|---|
|E1|`iced::subscription::channel`|`iced::stream::channel + run_with_id`|API изменился в iced 0.13|
|E2|`iced::application` для multi-window|`iced::daemon`|`application` не поддерживает view по window::Id|
|E3|`Padding::from([top,r,b,l])` с i32|`Padding { top, right, bottom, left }` struct|iced 0.13 не принимает массив|
|E4|замыкание в `on_key_press`|module-level `fn keyboard_shortcut`|fn pointer нужен хешируемый тип|
|E5|`run_with_id(address)`|`run_with_id((address, key))`|одинаковый ID → subscription не перезапускается|
|E6|`elem.width(N)`|`container(elem).width(N)`|у `Element` нет `.width()`|
|E7|вывод типа в условном if|явная `let x: Element<'a, Message>`|компилятор не выводит Theme параметр|
|E8|реальные позиции токенов в Live Field|процедурный LCG|`DomainSnapshot` не содержит per-token data|
|E9|подразумевалось|`features = ["canvas", "tokio"]`|требуется явно|

**Что было отложено из V1.0 (не реализовано вовсе):**

- `BenchRun` — no-op (`EngineCommand::RunBench` нет в протоколе)
- Нативный file picker (rfd) — кнопки Browse нет
- MenuBar — нет в iced 0.13 без сторонних crate
- DetachTab UI кнопка — зависит от MenuBar
- Welcome fade-in
- Multi-line text editor (Conversation — однострочный)
- Syntactic S1-S8 sparklines (данных нет в протоколе)
- ASHTI sector fill / flow lines / alert ring (System Map)
- Live Field реальные позиции токенов (протокол-gap)
- `axiom-broadcasting` не подключён к реальному Engine tick-loop (BRD-TD-07)

---

## 4. Текущее состояние кодовой базы

```
crates/axiom-protocol/        1 026 строк   41 тест
crates/axiom-broadcasting/      778 строк    6 тестов
crates/axiom-workstation/
  src/app.rs                  1 763 строк   (основная логика + тесты)
  src/ui/*.rs                 2 393 строк   (11 UI-модулей)
  src/connection.rs             185 строк
  src/settings.rs                67 строк
  ИТОГО workstation:          4 408 строк   39 тестов
```

`cargo test --workspace` — все тест-сьюты проходят (366+ тестов по всему workspace). `cargo clippy --workspace --all-targets -- -D warnings` — 0 ошибок.

---

## 5. Архитектурные детали, которые важно знать

**Bidirectional WebSocket в iced.** Подписка создаётся через `iced::stream::channel`. Внутри неё создаётся `(cmd_tx, cmd_rx)` канал. `cmd_tx` отправляется в app через `Message::CommandSenderReady`. В основном loop: `tokio::select!` на `stream.next()` (входящие от сервера) и `cmd_rx.next()` (исходящие из app). Это единственный способ делать bidirectional в iced — subscription не может возвращать данные обратно напрямую.

**`subscription_key`** — поле `u64` в `WorkstationApp`. Инкрементируется при смене адреса в ConfigApply. Передаётся как часть ID в `run_with_id((address.clone(), key), stream)`. Без этого iced не перезапускает subscription при изменении адреса.

**Placeholder.rs** существует (`pub fn placeholder_view`) но нигде не вызывается — все 8 вкладок реализованы. Мёртвый код, оставлен как скаффолд.

**`ConfigurationState.sections: Vec<ConfigSection>`** — пересобирается через `rebuild_sections()` при получении схемы или изменении настроек. Это workaround для lifetime iced: секции не могут быть вычислены локально внутри view-функции, нужно хранить в стейте.

**`AppPhase::Welcome / Main`** — при первом запуске (config-файл не существует) показывается Welcome. При `WsConnected` → переход в Main + `save_settings()` создаёт файл. Повторный запуск → сразу Main.

---

## 6. Открытые технические долги (приоритет сверху вниз)

**Блокирует полноценную работу:**

1. **BRD-TD-07** — `axiom-broadcasting` не подключён к тик-циклу реального Engine. Решается через `axiom-node` бинарник. `snapshot_for_broadcast()` уже экспортируется из `axiom-runtime`.
    
2. **WS10-TD-01** — Live Field показывает процедурные позиции, не реальные. Нужно добавить `token_field: Vec<TokenFieldPoint>` в `DomainSnapshot` в протоколе + заполнять из Engine.
    
3. **WS8-TD-02** — `EngineCommand::RunBench` отсутствует в `axiom-protocol/src/commands.rs`. `BenchRun` — no-op.
    

**Протокол-gaps:**

4. **BRD-TD-05** — `build_system_snapshot()` заполняет `SystemSnapshot` нулями для большинства полей (guardian_stats, layer_activations, last_dream_report, adapter_progress и т.д.).
    
5. **WS7-TD-01** — нет `syntactic_layer_activations: [u8; 8]` в `FrameWeaverStats`.
    

**UI недостатки:**

6. **WS9-TD-01** — нет MenuBar (iced 0.13). Опция: `iced_aw` crate или ждать iced 0.14+.
    
7. **WS4-TD-01/WS9-TD-03** — DetachTab реализован в app.rs, но нет UI-триггера.
    
8. **WS8-TD-01** — нет file picker (добавить `rfd = { version = "0.14", features = ["tokio"] }`).
    
9. **WS6-TD-01** — Conversation: однострочный `text_input` вместо `text_editor`.
    

Полный список с деталями: `/DEFERRED.md` версия 38.0.

---

## 7. Что нужно для полноценного запуска

Сейчас `cargo run -p axiom-workstation` **компилируется и запускается**, но без живого Engine будет показывать Welcome screen в состоянии "Connecting...". Чтобы всё заработало:

1. Нужен бинарник (`axiom-node` или модифицированный `axiom-cli`), который:
    
    - Создаёт `BroadcastServer::bind("127.0.0.1:9876")`
    - При каждом тике вызывает `handle.publish(event)` или `handle.broadcast_snapshot(snapshot)`
    - Это BRD-TD-07
2. Тогда Workstation подключится, получит `Hello` → перейдёт в Main, начнёт получать `Tick/State/Event` сообщения.
    

---

## 8. Ссылки на ключевые документы

|Документ|Путь|
|---|---|
|Архитектура Workstation|`docs/spec/Workstation/AXIOM_Workstation_02_Architecture.md`|
|UI Спека (окна)|`docs/spec/Workstation/AXIOM_Workstation_03A–03D_*.md`|
|WORKPLAN (история этапов)|`docs/spec/Workstation/AXIOM_Workstation_WORKPLAN.md`|
|Errata V1.0|`docs/spec/Workstation/erratas/Workstation_V1_0_errata.md`|
|Все deferred|`DEFERRED.md` (v38.0, секции WS-_, BRD-TD-_, WS-V2-_, COMP-_)|
|README workstation|`crates/axiom-workstation/README.md`|

---

_Отчёт актуален на коммит `421915a` (2026-05-05). Все тесты проходят, clippy чист._

---

Отчёт готов. Он охватывает все 11 этапов, 9 errata, полный список того что работает и что нет, архитектурные нюансы iced и открытые долги с приоритетами. Opus сможет ориентироваться с нуля.

Bash Read workspace test results

IN

grep "test result" /tmp/claude-1000/-home-chrnv-Axiom/8bb3eca3-ea1f-4458-a725-f9fe81cbb5e3/tasks/b7f0meujx.output | tail -20

OUT

[1;34mДобро пожаловать в Arch, chrnv![0m
/home/chrnv/.bashrc: строка 58: systemctl: command not found
[1;32mDNS (Unbound):[0m 
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 39 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.38s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.35s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.45s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

Всё чисто — ни одного `failed` во всём workspace. Фоновый прогон подтвердил.