# AXIOM SPECIFICATION: External Integration Layer V1.0

**Статус:** Архитектурная спецификация (planning)  
**Версия:** 1.0.0  
**Дата:** 2026-03-28  
**Назначение:** Как AXIOM соединяется с внешним миром — адаптеры, сенсоры, эффекторы, нейросети  
**Связанные спеки:** API В AXIOM, UCL V2.0, Ashti_Core V2.1, GENOME V1.0, GUARDIAN V1.0, Configuration System V1.0  
**Наследие:** ZeroClaw, Нейронки на Rust, NeuroGraph Gateway

---

## 1. Философия

AXIOM ядро существует в вакууме. Оно оперирует токенами, связями, событиями, полями — но не знает что такое текст, звук, изображение, мессенджер или shell-команда. Это не ограничение, а архитектурное решение: ядро остаётся чистым, детерминированным, тестируемым.

**Внешний слой** — это мост между хаосом реального мира и порядком семантического поля. Он выполняет три функции:

1. **Восприятие (Perception):** Сырые данные → токены. Текст, видео, звук, системные метрики превращаются в структурированные паттерны, понятные ядру.
2. **Действие (Execution):** Токены → действия. Результат обработки ядром превращается в shell-команды, сообщения, управляющие сигналы.
3. **Коммуникация (Communication):** Двусторонний канал с внешними клиентами — мессенджеры, API, CLI, WebSocket.

Внешний слой **не является частью ядра**. Он живёт за архитектурной границей (документ "API В AXIOM"). Ядро не импортирует HTTP, не знает про Telegram, не зависит от ML-фреймворков.

---

## 2. Архитектурная граница

```
┌──────────────────────────────────────────────────────────────────┐
│                     ВНЕШНИЙ МИР                                  │
│  Мессенджеры, Сенсоры, Камеры, Микрофоны, Shell, API-клиенты    │
└────────────────────────────┬─────────────────────────────────────┘
                             │
                   ┌─────────▼──────────┐
                   │   GATEWAY LAYER     │
                   │                     │
                   │  ┌───────────────┐  │
                   │  │  Perceptors   │  │  Восприятие: сырые данные → токены
                   │  ├───────────────┤  │
                   │  │  Effectors    │  │  Действие: токены → действия
                   │  ├───────────────┤  │
                   │  │  Channels     │  │  Коммуникация: мессенджеры, API
                   │  ├───────────────┤  │
                   │  │  ML Inference │  │  Нейросети: ONNX/Tract инференс
                   │  └───────────────┘  │
                   │                     │
                   │  Формирует UCL      │
                   │  Commands (64B)     │
                   └─────────┬───────────┘
                             │ UCL (64-byte binary frames)
                   ┌─────────▼──────────┐
                   │   AXIOM KERNEL      │
                   │                     │
                   │  COM → Frontier →   │
                   │  ASHTI → MAYA →     │
                   │  EXPERIENCE         │
                   │                     │
                   │  Возвращает         │
                   │  UclResult (32B)    │
                   └─────────────────────┘
```

**Правило:** Всё что выше границы — Gateway. Всё что ниже — Kernel. Они общаются только через UCL Commands (64 байта) и UclResult (32 байта). Никаких String, JSON, serde внутри ядра.

---

## 3. Компоненты Gateway Layer

### 3.1 Perceptors (Восприятие)

Perceptor — адаптер, который преобразует сырые данные из внешнего мира в токены AXIOM.

**Типы Perceptors:**

| Perceptor | Вход | Выход (токен) | ML-модель |
|-----------|------|--------------|-----------|
| TextPerceptor | Текст (UTF-8) | Токен с Shell-профилем [L5=high, L6=high] | Опционально: BERT для семантики |
| VisionPerceptor | Кадр видео (RGB) | Токены объектов с координатами | YOLO (через ONNX) |
| AudioPerceptor | Аудио поток (PCM) | Токен распознанной речи/звука | Whisper tiny / Silero VAD |
| SystemPerceptor | Метрики ОС (CPU, RAM, disk) | Токен с числовыми координатами | Нет (прямое кодирование) |
| MessagePerceptor | Сообщение из мессенджера | Токен с контекстом (автор, канал, текст) | Нет |

**Принцип работы:**

```rust
// Каждый Perceptor реализует один trait:
pub trait Perceptor {
    /// Тип сырых данных на входе
    type Input;

    /// Преобразовать сырые данные в UCL-команду InjectToken
    fn perceive(&self, input: Self::Input) -> Result<UclCommand, PerceptError>;

    /// Имя Perceptor (для логирования и GENOME access control)
    fn name(&self) -> &str;
}
```

Perceptor не знает о доменах, Arbiter, EXPERIENCE. Он только формирует UCL Command типа `InjectToken` с заполненным payload:

```
Сырые данные → Perceptor → UclCommand(InjectToken) → Ядро
```

Ядро обрабатывает InjectToken как обычную команду: токен создаётся в SUTRA(0), передаётся в EXPERIENCE(9), проходит через Arbiter и ASHTI(1-8), результат появляется в MAYA(10).

### 3.2 Effectors (Действие)

Effector — адаптер, который преобразует результат обработки ядром в действие во внешнем мире.

**Типы Effectors:**

| Effector | Вход (из MAYA) | Действие | Ограничения |
|----------|---------------|----------|-------------|
| ShellEffector | Паттерн "выполни команду" | `std::process::Command` | Белый список команд (GUARDIAN) |
| MessageEffector | Паттерн "отправь сообщение" | API мессенджера | Rate limiting |
| FileEffector | Паттерн "запиши файл" | Файловая система | Sandbox директория |
| SpeechEffector | Паттерн "произнеси" | TTS (Tacotron2/ONNX) | — |

**Принцип работы:**

```rust
pub trait Effector {
    /// Тип результата во внешнем мире
    type Output;

    /// Преобразовать UclResult в действие
    fn execute(&self, result: &UclResult, context: &EffectorContext) -> Result<Self::Output, EffectError>;

    /// Имя Effector (для GENOME access control)
    fn name(&self) -> &str;
}
```

Effector подписан на выход MAYA(10). Когда MAYA формирует итоговую проекцию, Gateway Layer читает результат и направляет соответствующему Effector'у.

**Безопасность:** Каждое действие Effector проверяется GUARDIAN перед исполнением. ShellEffector особенно критичен — только команды из белого списка (определённого в GENOME или CODEX) могут быть выполнены.

### 3.3 Channels (Коммуникация)

Channel — двусторонний адаптер для общения с внешними клиентами.

**Типы Channels:**

| Channel | Протокол | Направление |
|---------|---------|-------------|
| TelegramChannel | Telegram Bot API (polling/webhook) | Вход + Выход |
| CliChannel | stdin/stdout | Вход + Выход |
| WebSocketChannel | WebSocket | Вход + Выход (streaming) |
| RestChannel | HTTP REST | Вход + Выход (request/response) |

**Принцип работы:**

Channel объединяет Perceptor (входящее сообщение → токен) и Effector (результат → ответное сообщение) в единый поток:

```
Telegram: пользователь отправил "привет"
  → TelegramChannel.receive()
  → MessagePerceptor.perceive("привет") → UclCommand(InjectToken)
  → Ядро обрабатывает → UclResult
  → MessageEffector.execute(result) → "Привет! Чем могу помочь?"
  → TelegramChannel.send("Привет! Чем могу помочь?")
```

```rust
pub trait Channel {
    /// Запустить канал (начать слушать входящие)
    async fn start(&mut self, engine: Arc<Mutex<AxiomEngine>>);

    /// Остановить канал
    async fn stop(&mut self);

    /// Имя канала (для GENOME access control)
    fn name(&self) -> &str;
}
```

### 3.4 ML Inference (Нейросети)

Нейросети — инструментальный слой внутри Gateway. Они используются Perceptors для преобразования сырых данных, но не являются частью ядра.

**Принципы:**

1. **Инференс на Rust, тренировка вне.** Модели обучаются в Python (PyTorch), экспортируются в ONNX. В Rust запускаются через лёгкие движки.

2. **Изоляция.** ML-модели запускаются в отдельном потоке/процессе. Результаты проверяются GUARDIAN. Adversarial-атаки не могут повлиять на ядро — только на качество входных токенов.

3. **Горячий путь не блокируется.** ML-инференс асинхронный. Ядро не ждёт результата нейросети — оно обрабатывает то, что пришло. Если VisionPerceptor ещё не распознал кадр, ядро работает с предыдущими данными.

**Движки инференса:**

| Движок | Применение | Зависимости |
|--------|-----------|-------------|
| `tract` | Сложные модели (Whisper, BERT), динамические размеры | Чистый Rust |
| `ort` | ONNX Runtime, максимальная совместимость | C++ библиотека |

**Рекомендация:** Начать с `tract` для простых моделей. Перейти на `ort` при необходимости GPU-ускорения.

**Расположение моделей:**

```
models/
├── vision/
│   └── yolo_tiny.onnx
├── audio/
│   └── whisper_tiny.onnx
└── text/
    └── sentiment.onnx
```

Модели загружаются при старте Gateway. Версионируются. PROBE(5) может периодически проверять наличие обновлений (будущая функциональность).

---

## 4. Маппинг на домены ASHTI

Внешний слой **не добавляет новых доменов**. Все 11 доменов Ashti_Core остаются без изменений. Компоненты Gateway маппятся на существующую архитектуру:

| Компонент Gateway | Роль | Маппинг на AXIOM |
|---|---|---|
| Perceptors | Восприятие | Формируют UCL Commands → токены создаются в SUTRA(0) |
| Effectors | Действие | Читают результат MAYA(10) → выполняют во внешнем мире |
| Channels | Коммуникация | Perceptor + Effector + транспорт |
| ML Inference | Инструмент Perceptors | Не видим ядром |
| Фоновые проверки | Heartbeat | PROBE(5) + Heartbeat V2.0 |
| Безопасность | GUARDIAN | GUARDIAN V1.0 проверяет действия Effectors |
| Память взаимодействий | REFLECTOR | EXPERIENCE(9) / REFLECTOR зона |
| Скиллы | SKILLSET | EXPERIENCE(9) / SKILLSET зона |

**Термины из NeuroGraph которые НЕ переносятся в AXIOM:**

| Термин NG | Почему не нужен | Аналог в AXIOM |
|-----------|----------------|----------------|
| WEAVER | Дублирует Arbiter + ASHTI | Arbiter V1.0 + ASHTI(1-8) |
| JERA | Дублирует Heartbeat | Heartbeat V2.0 |
| PERCEPTOR (как домен) | Не домен, а адаптер | Gateway Layer / Perceptor trait |
| SignalGateway (Python) | Заменён на Rust-адаптеры | Gateway Layer |

---

## 5. Crate-структура

Gateway Layer живёт **вне workspace ядра** или как отдельные crates:

```
axiom/
├── crates/                     # Ядро (существующий workspace)
│   ├── axiom-core/
│   ├── axiom-runtime/
│   └── ...
│
├── gateway/                    # Внешний слой (отдельный workspace или binary)
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs
│   │   ├── perceptors/
│   │   │   ├── mod.rs
│   │   │   ├── text.rs         # TextPerceptor
│   │   │   ├── message.rs      # MessagePerceptor
│   │   │   ├── vision.rs       # VisionPerceptor (использует ML)
│   │   │   ├── audio.rs        # AudioPerceptor (использует ML)
│   │   │   └── system.rs       # SystemPerceptor
│   │   ├── effectors/
│   │   │   ├── mod.rs
│   │   │   ├── shell.rs        # ShellEffector
│   │   │   ├── message.rs      # MessageEffector
│   │   │   └── file.rs         # FileEffector
│   │   ├── channels/
│   │   │   ├── mod.rs
│   │   │   ├── telegram.rs     # TelegramChannel
│   │   │   ├── cli.rs          # CliChannel
│   │   │   ├── websocket.rs    # WebSocketChannel
│   │   │   └── rest.rs         # RestChannel
│   │   └── ml/
│   │       ├── mod.rs
│   │       ├── engine.rs       # Обёртка над tract/ort
│   │       └── models.rs       # Загрузка и управление моделями
│   │
│   └── models/                 # ONNX модели
│       ├── vision/
│       ├── audio/
│       └── text/
│
└── bin/
    └── axiom-agent/            # Бинарник: ядро + gateway + конфигурация
        ├── Cargo.toml          # Зависит от axiom-runtime + gateway
        ├── src/
        │   └── main.rs         # Точка входа: загрузить GENOME → создать ядро → подключить channels
        └── config/
            ├── genome.yaml
            ├── channels.yaml   # Какие каналы активировать
            └── models.yaml     # Какие ML-модели загрузить
```

**Почему отдельно от ядра:**
- Ядро остаётся без внешних зависимостей (serde_yaml максимум).
- Gateway тянет tokio, reqwest, tract/ort, telegram-bot-api — тяжёлые зависимости.
- Ядро компилируется быстро (важно для тестов). Gateway — отдельно.
- Разные люди/модели могут работать над ядром и gateway параллельно.

---

## 6. Поток данных: от сообщения к ответу

Полный цикл на примере Telegram-бота:

```
1. Пользователь отправляет "какая погода?" в Telegram

2. TelegramChannel.receive()
   → message = "какая погода?", author = "user123", chat_id = 456

3. MessagePerceptor.perceive(message)
   → UclCommand {
       opcode: InjectToken,
       payload: Token {
           sutra_id: auto_generated,
           type_flags: TEXT_QUERY,
           position: encoded_from_text,     // семантическое кодирование
           valence: 0,                       // нейтральный запрос
           mass: 128,                        // стандартный вес
           temperature: 200,                 // высокая пластичность (новый запрос)
       }
     }

4. Ядро обрабатывает:
   SUTRA(0) → EXPERIENCE(9): резонансный поиск
   → Если рефлекс (уже отвечали на "какая погода?") → Arbiter → GUARDIAN → MAYA(10)
   → Медленный путь (всегда): ASHTI(1-8) обрабатывают
     → PROBE(5) может инициировать запрос к внешнему API погоды
     → EXECUTION(1) формирует ответ
     → MAYA(10) собирает итог

5. UclResult возвращается в Gateway

6. MessageEffector.execute(result)
   → Формирует текстовый ответ: "Сейчас в Варшаве +12°C, облачно"

7. TelegramChannel.send(chat_id=456, text="Сейчас в Варшаве +12°C, облачно")

8. Обратная связь:
   EXPERIENCE(9) записывает: паттерн "какая погода?" → ответ "Варшава +12°C"
   REFLECTOR обновляет статистику
   При повторном вопросе — рефлекс будет быстрее
```

---

## 7. Безопасность

### 7.1 GUARDIAN контролирует Effectors

Каждое действие Effector'а проходит через GUARDIAN:

```rust
// В Gateway, перед выполнением действия:
if !guardian.enforce_access(ModuleId::ShellEffector, ResourceId::OsShell, Permission::Execute) {
    return Err(EffectError::AccessDenied);
}
```

### 7.2 Белый список shell-команд

ShellEffector выполняет **только** команды из белого списка. Список определяется в CODEX(3) или в отдельном конфиге:

```yaml
# config/shell_whitelist.yaml
allowed_commands:
  - ls
  - cat
  - grep
  - curl
  - date
  - df
  - free

forbidden_patterns:
  - "rm -rf"
  - "sudo"
  - "chmod"
  - "dd"
```

GUARDIAN проверяет каждую команду перед исполнением.

### 7.3 Изоляция ML-моделей

Нейросетевые модели запускаются в отдельном потоке. Их результаты — просто данные (координаты, метки, уверенность). Они не могут напрямую влиять на ядро, только через формирование токенов в Perceptor'е. Adversarial-атака на модель может испортить входные данные, но GUARDIAN проверяет узоры в доменах и ингибирует подозрительные паттерны.

### 7.4 Rate limiting

Channels имеют rate limiting для предотвращения flood-атак:

```rust
pub struct ChannelConfig {
    pub max_messages_per_second: u32,
    pub max_message_size: usize,
    pub cooldown_on_flood: Duration,
}
```

---

## 8. Три уровня сжатия (из NeuroGraph, адаптировано)

Эффективность Gateway обеспечивается тремя уровнями сжатия:

### Уровень 1: Семантическое сжатие (в Perceptors)

Сырые данные (текст, видео, звук) сжимаются до токена (64 байта) с Shell-профилем (8 байт). Длинный текст → один токен с семантическими координатами. Кадр видео → несколько токенов объектов. Сжатие с потерями, но сохраняющее ключевые семантические свойства.

### Уровень 2: Структурное сжатие (в ядре)

Token = 64 байта, Connection = 64 байта, Event = 32 байта. Фиксированные размеры, `repr(C, align(...))`. Кэш-линия = структура. Подтверждено бенчмарками: Token::new = 24 ns.

### Уровень 3: Транспортное сжатие (в Channels)

UCL Command = 64 байта. UclResult = 32 байта. Бинарный протокол, zero-allocation. Для WebSocket: опциональное DEFLATE-сжатие для длинных потоков событий.

---

## 9. Конфигурация

### 9.1 channels.yaml

```yaml
channels:
  telegram:
    enabled: true
    bot_token: "${TELEGRAM_BOT_TOKEN}"  # Из переменной окружения
    polling_interval_ms: 1000
    max_messages_per_second: 10

  cli:
    enabled: true

  websocket:
    enabled: false
    port: 8080

  rest:
    enabled: false
    port: 3000
```

### 9.2 models.yaml

```yaml
ml_models:
  vision:
    engine: tract
    path: models/vision/yolo_tiny.onnx
    input_size: [640, 640, 3]
    enabled: false

  audio:
    engine: tract
    path: models/audio/whisper_tiny.onnx
    sample_rate: 16000
    enabled: false

  sentiment:
    engine: tract
    path: models/text/sentiment.onnx
    enabled: false
```

---

## 10. План реализации

Интеграция с роадмапом Ashti_Core V2:

| Этап роадмапа | Что добавляется в Gateway |
|------|-----|
| После Этапа 2 (Storm Control) | **Gateway MVP:** CliChannel + TextPerceptor + MessageEffector. Минимальный цикл: текст → ядро → ответ. |
| После Этапа 3 (REFLECTOR) | **Telegram:** TelegramChannel. Бот отвечает на сообщения. REFLECTOR запоминает диалоги. |
| После Этапа 4 (GridHash) | **Shell:** ShellEffector + белый список. Бот выполняет безопасные команды. |
| После Этапа 5 (Адаптивные пороги) | **ML:** VisionPerceptor + AudioPerceptor. Бот видит и слышит. |
| После Этапа 6 (Масштабирование) | **Multi-channel:** WhatsApp, Discord, WebSocket. Распределённый режим. |

**Принцип:** Gateway наращивается параллельно с ядром. Каждый новый Channel/Perceptor/Effector — независимый модуль, не требующий изменений в ядре.

---

## 11. Инварианты

1. **Изоляция.** Ядро не знает о существовании Gateway. Ядро не импортирует tokio, reqwest, telegram-bot-api, tract. Общение только через UCL (64B) → UclResult (32B).
2. **Безопасность.** Каждое действие Effector'а проверяется GUARDIAN. Shell-команды — только из белого списка.
3. **Асинхронность.** ML-инференс и сетевые операции не блокируют ядро. Ядро работает синхронно и детерминировано.
4. **Детерминизм ядра.** Gateway может быть недетерминирован (сетевые задержки, ML-вариации). Ядро — всегда детерминировано. Граница проходит по UCL Command.
5. **Токенизация.** Все сырые данные превращаются в токены перед входом в ядро. Ядро не обрабатывает текст, видео, звук — только токены.

---

## 12. История изменений

- **V1.0**: Первая версия. Три компонента (Perceptors, Effectors, Channels) + ML Inference. Маппинг на Ashti_Core V2.1. Crate-структура. Безопасность. Три уровня сжатия. План реализации привязан к роадмапу.
