# Connection Specification v5.0 — Complete Architecture

**Статус:** Final Implementation Specification  
**Версия:** 5.0.0  
**Дата:** 2025-12-01  
**Размер:** 128 байт (выравнено по 128-байтной границе)  
**Парадигма:** Гипер-Вектор-Контекст  
**Магия:** "NGCONN5.0" (8 байт, ASCII)

---

## **1. БАЗОВЫЕ ПРИНЦИПЫ**

1. Связь — N-мерный вектор силы в пространстве смыслов
2. Каждая связь соединяет от 2 до 8 токенов
3. Связь имеет внутреннее состояние и эволюционирует
4. Связь контекстуально-зависима
5. Связь обладает временной и ритмической динамикой
6. Все параметры нормализованы для эффективных вычислений

---

## **2. ПОЛНАЯ СТРУКТУРА (128 БАЙТ)**

### **2.1. ЗАГОЛОВОК (16 байт)**

**0-7: MAGIC_ID (8 байт)**
- ASCII: "NGCONN5.0"
- Для идентификации формата

**8-11: VERSION (4 байта)**
- uint32: 0x05000000 (v5.0.0)
- MAJOR в старшем байте

**12-15: HEADER_FLAGS (4 байта)**
- Бит 0: IS_HYPER_CONNECTION (1 = гиперсвязь)
- Бит 1: IS_CLUSTER_REFERENCE (1 = ссылка на кластер)
- Бит 2: IS_META_CONNECTION (1 = мета-связь)
- Бит 3: IS_QUANTUM_STATE (1 = квантовое состояние)
- Бит 4: IS_ENCRYPTED (1 = данные зашифрованы)
- Бит 5: IS_COMPRESSED (1 = данные сжаты)
- Бит 6-31: RESERVED

---

### **2.2. ИДЕНТИТЕТ И ТИПОЛОГИЯ (32 байта)**

**16-19: CONNECTION_ID (4 байта)**
- uint32: Уникальный ID связи
- Генерируется как хэш(токены + время)

**20-23: CREATION_TIMESTAMP (4 байта)**
- uint32: Unix time создания
- Секунды с 1970

**24-27: TYPE_SYSTEM (4 байта)**
- uint16 (24-25): BASE_TYPE (0-65535)
- uint8 (26): TYPE_CATEGORY (0-255)
- uint8 (27): TYPE_SUBCATEGORY (0-255)

**28-31: SEMANTIC_FLAGS (4 байта)**
- uint32 битовая маска:
  - Бит 0: IMMUTABLE
  - Бит 1: BIDIRECTIONAL
  - Бит 2: TRANSITIVE
  - Бит 3: SYMMETRIC
  - Бит 4: REFLEXIVE
  - Бит 5: ASYMMETRIC
  - Бит 6: IRREFLEXIVE
  - Бит 7-15: SEMANTIC_MODIFIERS
  - Бит 16-23: WEIGHT_CLASS (0-255)
  - Бит 24-31: SEMANTIC_INTENSITY (0-255)

**32-35: TOKEN_COUNT_AND_INDEX (4 байта)**
- uint8 (32): TOKEN_COUNT (2-8)
- uint8 (33): PRIMARY_TOKEN_INDEX
- uint8 (34): SECONDARY_TOKEN_INDEX
- uint8 (35): TOKEN_ARRAY_OFFSET (указатель на внешний массив)

**36-47: TOKEN_IDS (12 байт)**
- uint32[3]: первые 3 токена
- Остальные токены хранятся по TOKEN_ARRAY_OFFSET

---

### **2.3. ФИЗИЧЕСКИЕ ПАРАМЕТРЫ (32 байта)**

**48-51: STRENGTH_VECTOR_X (4 байта)**
- float32: Компонента силы по X

**52-55: STRENGTH_VECTOR_Y (4 байта)**
- float32: Компонента силы по Y

**56-59: STRENGTH_VECTOR_Z (4 байта)**
- float32: Компонента силы по Z

**60-63: STRENGTH_VECTOR_W (4 байта)**
- float32: Компонента силы по W (абстрактная)

**64-67: RIGIDITY_TENSOR (4 байта)**
- float32: Коеффициент жёсткости (0.0-1.0)

**68-71: PREFERRED_DISTANCE (4 байта)**
- float32: Целевое расстояние

**72-75: ENERGY_CURRENT (4 байта)**
- float32: Текущая энергия связи

**76-79: ENERGY_CAPACITY (4 байта)**
- float32: Максимальная энергия

---

### **2.4. ДИНАМИЧЕСКОЕ СОСТОЯНИЕ (32 байта)**

**80-83: ACTIVATION_COUNT (4 байта)**
- uint32: Сколько раз активировалась

**84-87: LAST_ACTIVATION_TIMESTAMP (4 байта)**
- uint32: Unix time последней активации

**88-91: ACTIVATION_FREQUENCY (4 байта)**
- float32: Частота активаций (в герцах)

**92-95: TEMPERATURE (4 байта)**
- float32: Термодинамическая температура (0.0-1.0)

**96-99: ENTROPY (4 байта)**
- float32: Энтропия состояния (0.0-1.0)

**100-103: COHERENCE (4 байта)**
- float32: Когерентность (0.0-1.0)

**104-107: PHASE (4 байта)**
- float32: Фаза ритмического цикла (0.0-6.283)

**108-111: FREQUENCY (4 байта)**
- float32: Базовая частота ритма (0.0-100.0 Гц)

---

### **2.5. ПРОСТРАНСТВЕННО-ВРЕМЕННОЙ КОНТЕКСТ (32 байта)**

**112-119: TIME_VECTOR (8 байт)**
- float64: 64-битный временной вектор
- Кодирует: абсолютное время, скорость, ускорение, фазу

**120-123: SPATIAL_CONTEXT_HASH (4 байта)**
- uint32: Хэш пространственного контекста

**124-127: CAUSAL_CHAIN_ID (4 байта)**
- uint32: Идентификатор причинной цепи

**128-131: RHYTHM_PATTERN (4 байта)**
- uint32: Паттерн ритмической активности
- Бит 0-7: BASE_RHYTHM_TYPE
- Бит 8-15: HARMONICS_PATTERN
- Бит 16-23: MODULATION_TYPE
- Бит 24-31: SYNC_FLAGS

**132-135: CONTEXT_DEPENDENCY (4 байта)**
- float32: Степень зависимости от контекста (0.0-1.0)

**136-139: SPATIAL_ANCHOR_X (4 байта)**
- float32: Якорная точка X

**140-143: SPATIAL_ANCHOR_Y (4 байта)**
- float32: Якорная точка Y

**144-147: SPATIAL_ANCHOR_Z (4 байта)**
- float32: Якорная точка Z

**148-151: SPATIAL_ANCHOR_W (4 байта)**
- float32: Якорная точка W

---

### **2.6. МЕТАДАННЫЕ И РЕЗЕРВ (48 байт)**

**152-155: METADATA_POINTER (4 байта)**
- uint32: Указатель на внешние метаданные

**156-159: CREATOR_SIGNATURE (4 байта)**
- uint32: Подпись создателя связи

**160-163: VALIDATION_HASH (4 байта)**
- uint32: Хэш для проверки целостности

**164-167: ACCESS_CONTROL (4 байта)**
- uint32: Битовая маска контроля доступа
- Бит 0-7: SECURITY_LEVEL
- Бит 8-15: PERMISSION_FLAGS
- Бит 16-23: OWNER_ID
- Бит 24-31: GROUP_ID

**168-171: EVOLUTION_COUNTER (4 байта)**
- uint32: Счётчик эволюционных изменений

**172-175: STABILITY_INDEX (4 байта)**
- float32: Индекс стабильности (0.0-1.0)

**176-179: CONFIDENCE_LEVEL (4 байта)**
- float32: Уровень уверенности (0.0-1.0)

**180-183: HEALTH_METRIC (4 байта)**
- float32: Метрика здоровья связи (0.0-1.0)

**184-187: AGE_NORMALIZED (4 байта)**
- float32: Нормализованный возраст (0.0-1.0)

**188-191: UTILIZATION_RATE (4 байта)**
- float32: Коэффициент использования (0.0-1.0)

**192-195: RESONANCE_FACTOR (4 байта)**
- float32: Фактор резонанса с окружением

**196-199: COUPLING_STRENGTH (4 байта)**
- float32: Сила связи с другими связями

**200-203: INFORMATION_DENSITY (4 байта)**
- float32: Информационная плотность

**204-207: SEMANTIC_ENTROPY (4 байта)**
- float32: Семантическая энтропия

**208-211: TEMPORAL_COHERENCE (4 байта)**
- float32: Временная когерентность

**212-215: SPATIAL_COHERENCE (4 байта)**
- float32: Пространственная когерентность

**216-219: CAUSAL_STRENGTH (4 байта)**
- float32: Сила причинности

**220-223: TELEOLOGICAL_WEIGHT (4 байта)**
- float32: Телеологический вес (целеполагание)

**224-227: EMERGENT_PROPERTY_FLAG (4 байта)**
- uint32: Флаги эмерджентных свойств

**228-231: QUANTUM_STATE_FLAGS (4 байта)**
- uint32: Флаги квантового состояния
- Бит 0: SUPERPOSITION
- Бит 1: ENTANGLED
- Бит 2: COHERENT
- Бит 3: DECOHERED
- Бит 4: OBSERVED
- Бит 5-31: QUANTUM_MODIFIERS

**232-235: HYPER_CONNECTION_INDEX (4 байта)**
- uint32: Индекс в массиве гиперсвязей

**236-239: CLUSTER_MEMBERSHIP (4 байта)**
- uint32: Идентификатор кластера

**240-243: META_CONNECTION_COUNT (4 байта)**
- uint32: Количество мета-связей

**244-247: DYNAMIC_FLAGS (4 байта)**
- uint32: Динамические флаги состояния
- Бит 0: ACTIVE
- Бит 1: REINFORCED
- Бит 2: DECAYING
- Бит 3: SATURATED
- Бит 4: DEPLETED
- Бит 5: RESONATING
- Бит 6: LOCKED
- Бит 7: PENDING_DELETE
- Бит 8-31: STATE_MODIFIERS

**248-251: UPDATE_SEQUENCE (4 байта)**
- uint32: Последовательный номер обновления

**252-255: CHECKSUM (4 байта)**
- uint32: Контрольная сумма структуры

---

## **3. ТИПЫ СВЯЗЕЙ (TYPE_SYSTEM)**

### **3.1. КАТЕГОРИИ (TYPE_CATEGORY)**

**0x00-0x0F: Семантические ядра**
- 0x00: UNDEFINED
- 0x01: IDENTITY
- 0x02: SYNONYM
- 0x03: ANTONYM
- 0x04: HYPERNYM
- 0x05: HYPONYM
- 0x06: MERONYM
- 0x07: HOLONYM
- 0x08: SYNTHETIC
- 0x09: ANALYTIC
- 0x0A-0x0F: RESERVED

**0x10-0x1F: Каузально-временные**
- 0x10: CAUSE
- 0x11: EFFECT
- 0x12: TEMPORAL_BEFORE
- 0x13: TEMPORAL_AFTER
- 0x14: TEMPORAL_DURING
- 0x15: ENABLES
- 0x16: PREVENTS
- 0x17: REQUIRES
- 0x18: FACILITATES
- 0x19: INHIBITS
- 0x1A-0x1F: RESERVED

**0x20-0x2F: Пространственные**
- 0x20: SPATIAL_NEAR
- 0x21: SPATIAL_FAR
- 0x22: SPATIAL_INSIDE
- 0x23: SPATIAL_OUTSIDE
- 0x24: SPATIAL_ADJACENT
- 0x25: SPATIAL_ABOVE
- 0x26: SPATIAL_BELOW
- 0x27: SPATIAL_BETWEEN
- 0x28: SPATIAL_SURROUNDS
- 0x29-0x2F: RESERVED

**0x30-0x3F: Логические**
- 0x30: LOGICAL_AND
- 0x31: LOGICAL_OR
- 0x32: LOGICAL_NOT
- 0x33: LOGICAL_IMPLIES
- 0x34: LOGICAL_EQUIV
- 0x35: LOGICAL_XOR
- 0x36: LOGICAL_NAND
- 0x37: LOGICAL_NOR
- 0x38: LOGICAL_XNOR
- 0x39-0x3F: RESERVED

**0x40-0x4F: Ассоциативные**
- 0x40: ASSOCIATION
- 0x41: COOCCURRENCE
- 0x42: SIMILARITY
- 0x43: CONTRAST
- 0x44: CORRELATION
- 0x45: COVARIANCE
- 0x46: DEPENDENCY
- 0x47: INDEPENDENCE
- 0x48-0x4F: RESERVED

**0x50-0x5F: Структурные**
- 0x50: HIERARCHY
- 0x51: COMPOSITION
- 0x52: AGGREGATION
- 0x53: CONTAINMENT
- 0x54: MEMBERSHIP
- 0x55: OWNERSHIP
- 0x56: PARTITION
- 0x57: MERGE
- 0x58-0x5F: RESERVED

**0x60-0x6F: Функциональные**
- 0x60: FUNCTION
- 0x61: INSTRUMENT
- 0x62: AGENT
- 0x63: PATIENT
- 0x64: BENEFICIARY
- 0x65: EXPERIENCER
- 0x66: THEME
- 0x67: GOAL
- 0x68-0x6F: RESERVED

**0x70-0x7F: Эмоциональные**
- 0x70: AFFINITY
- 0x71: AVERSION
- 0x72: EMPATHY
- 0x73: ATTRACTION
- 0x74: REPULSION
- 0x75: TRUST
- 0x76: DISTRUST
- 0x77: FEAR
- 0x78-0x7F: RESERVED

**0x80-0x8F: Метафорические**
- 0x80: METAPHOR
- 0x81: ANALOGY
- 0x82: SYMBOL
- 0x83: ALLEGORY
- 0x84: PARABLE
- 0x85: ARCHETYPE
- 0x86: PROTOTYPE
- 0x87: STEREOTYPE
- 0x88-0x8F: RESERVED

**0x90-0x9F: Правила и законы**
- 0x90: AXIOM
- 0x91: THEOREM
- 0x92: LAW
- 0x93: RULE
- 0x94: PRINCIPLE
- 0x95: POSTULATE
- 0x96: COROLLARY
- 0x97: LEMMA
- 0x98-0x9F: RESERVED

**0xA0-0xAF: Динамические**
- 0xA0: ACTIVATION
- 0xA1: INHIBITION
- 0xA2: MODULATION
- 0xA3: AMPLIFICATION
- 0xA4: ATTENUATION
- 0xA5: RESONANCE
- 0xA6: DAMPING
- 0xA7: FEEDBACK
- 0xA8-0xAF: RESERVED

**0xB0-0xBF: Квантовые**
- 0xB0: SUPERPOSITION
- 0xB1: ENTANGLEMENT
- 0xB2: COHERENCE
- 0xB3: INTERFERENCE
- 0xB4: TUNNELING
- 0xB5: TELEPORTATION
- 0xB6: OBSERVATION
- 0xB7: COLLAPSE
- 0xB8-0xBF: RESERVED

**0xC0-0xCF: Телеологические**
- 0xC0: PURPOSE
- 0xC1: GOAL
- 0xC2: INTENTION
- 0xC3: MOTIVATION
- 0xC4: DESIRE
- 0xC5: NEED
- 0xC6: FUNCTION
- 0xC7: ROLE
- 0xC8-0xCF: RESERVED

**0xD0-0xDF: Эпистемические**
- 0xD0: KNOWLEDGE
- 0xD1: BELIEF
- 0xD2: OPINION
- 0xD3: HYPOTHESIS
- 0xD4: THEORY
- 0xD5: EVIDENCE
- 0xD6: PROOFБез названия
- 0xD7: ARGUMENT
- 0xD8-0xDF: RESERVED

**0xE0-0xEF: Социальные**
- 0xE0: FRIENDSHIP
- 0xE1: ENMITY
- 0xE2: COOPERATION
- 0xE3: COMPETITION
- 0xE4: POWER
- 0xE5: INFLUENCE
- 0xE6: AUTHORITY
- 0xE7: STATUS
- 0xE8-0xEF: RESERVED

**0xF0-0xFF: Пользовательские и экспериментальные**
- 0xF0-0xFE: CUSTOM_TYPES
- 0xFF: EXPERIMENTAL

---

## **4. КВАНТОВЫЕ СОСТОЯНИЯ**

### **4.1. QUANTUM_STATE_FLAGS**

- SUPERPOSITION (бит 0): Связь существует в нескольких состояниях одновременно
- ENTANGLED (бит 1): Связана с другими связями квантовой запутанностью
- COHERENT (бит 2): Сохраняет квантовую когерентность
- DECOHERED (бит 3): Произошла декогеренция
- OBSERVED (бит 4): Состояние было измерено/наблюдаемо
- QUANTUM_MODIFIERS (биты 5-31): Дополнительные параметры квантового состояния

### **4.2. КВАНТОВЫЕ ПАРАМЕТРЫ**

- COHERENCE: Степень квантовой когерентности (0.0-1.0)
- ENTANGLEMENT_STRENGTH: Сила запутанности с другими связями
- SUPERPOSITION_WEIGHT: Вес в суперпозиции состояний
- OBSERVATION_PROBABILITY: Вероятность коллапса при наблюдении
- QUANTUM_NOISE: Уровень квантовых флуктуаций

---

## **5. РИТМИЧЕСКИЕ ПАТТЕРНЫ**

### **5.1. RHYTHM_PATTERN**

**BASE_RHYTHM_TYPE (биты 0-7):**

- 0x00: NO_RHYTHM
- 0x01: ALPHA (8-12 Гц)
- 0x02: BETA (12-30 Гц)
- 0x03: THETA (4-8 Гц)
- 0x04: DELTA (0.5-4 Гц)
- 0x05: GAMMA (30-100 Гц)

- 0x06: ULTRADIAN (>24 часов)
- 0x07: CIRCADIAN (24 часа)
- 0x08: INFRADIAN (<24 часов, например месячные, сезонные циклы)
- 0x09: CHAOTIC (детерминированный хаос)
- 0x0A: PERIODIC (строго периодический)
- 0x0B: APERIODIC (непериодический)
- 0x0C: BURSTING (пакетная активность)
- 0x0D: TONIC (постоянная активность)
- 0x0E: PHASIC (фазовая активность)
- 0x0F: BIMODAL (двухмодальный)
- 0x10: MULTIMODAL (многомодальный)
- 0x11: STOCHASTIC (стохастический)
- 0x12: DETERMINISTIC (детерминированный)
- 0x13: SYNCOPATED (синкопированный)
- 0x14: POLYRHYTHMIC (полиритмия)
- 0x15: HARMONIC (гармонический)
- 0x16: INHARMONIC (негармонический)
- 0x17: RESONANT (резонансный)
- 0x18: DAMPED (затухающий)
- 0x19: AMPLIFIED (усиливающийся)
- 0x1A: MODULATED (модулированный)
- 0x1B: PULSED (импульсный)
- 0x1C: WAVEFORM (форма волны: синус, квадрат, пила)
- 0x1D: FRACTAL (фрактальный паттерн)
- 0x1E: SPIRAL (спиральный)
- 0x1F: HELICAL (винтовой)
- 0x20-0xFF: RESERVED (зарезервировано для будущих ритмических паттернов)

**CIRCADIAN (24 часа)**

**BASE_RHYTHM_TYPE (биты 0-7):**
- 0x00: NO_RHYTHM
- 0x01: ALPHA (8-12 Гц)
- 0x02: BETA (12-30 Гц)
- 0x03: THETA (4-8 Гц)
- 0x04: DELTA (0.5-4 Гц)
- 0x05: GAMMA (30-100 Гц)
- 0x06: ULTRADIAN (>24 часов)
- 0x07: CIRCADIAN (24 часа)
- 0x08: INFRADIAN (<24 часов)
- 0x09: CHAOTIC
- 0x0A: PERIODIC
- 0x0B: APERIODIC
- 0x0C: BURSTING
- 0x0D: TONIC
- 0x0E: PHASIC
- 0x0F-0xFF: RESERVED

**HARMONICS_PATTERN (биты 8-15):**
- Бит 8: HAS_SECOND_HARMONIC
- Бит 9: HAS_THIRD_HARMONIC
- Бит 10: HAS_FIFTH_HARMONIC
- Бит 11: HAS_OCTAVE
- Бит 12: HAS_SUBHARMONICS
- Бит 13: HAS_FRACTAL_PATTERN
- Бит 14-15: HARMONIC_COMPLEXITY (0-3)

- 00: Простой (только основная частота)
- 01: Средний (до 3 гармоник)
- 10: Сложный (до 7 гармоник)
- 11: Очень сложный (>7 гармоник, побочные частоты)

**MODULATION_TYPE (биты 16-23):**
- 0x00: NO_MODULATION
- 0x01: AMPLITUDE_MODULATION (AM)
- 0x02: FREQUENCY_MODULATION (FM)
- 0x03: PHASE_MODULATION (PM)
- 0x04: PULSE_WIDTH_MODULATION (PWM)
- 0x05: CHAOTIC_MODULATION (хаотическая)
- 0x06: SYNC_MODULATION (синхронная)
- 0x07: ASYNC_MODULATION (асинхронная)
- 0x08: CROSS_MODULATION (перекрёстная)
- 0x09: FEEDBACK_MODULATION (обратная связь)
- 0x0A: FEEDFORWARD_MODULATION (прямая связь)
- 0x0B: RING_MODULATION (кольцевая)
- 0x0C: SIDEBAND_MODULATION (боковые полосы)
- 0x0D: QUADRATURE_MODULATION (квадратурная)
- 0x0E: DIFFERENTIAL_MODULATION (дифференциальная)
- 0x0F: ADAPTIVE_MODULATION (адаптивная)
- 0x10: MULTIPLEX_MODULATION (мультиплексная)
- 0x11-0xFF: RESERVED

**SYNC_FLAGS (биты 24-31):**
- Бит 24: PHASE_LOCKED
- Бит 25: FREQUENCY_LOCKED
- Бит 26: MASTER_RHYTHM
- Бит 27: SLAVE_RHYTHM
- Бит 28: BIDIRECTIONAL_SYNC
- Бит 29: UNIDIRECTIONAL_SYNC
- Бит 30: CHAINED_SYNC
- Бит 31: RESERVED

---

## **6. ДИНАМИЧЕСКИЕ ФЛАГИ**

### **6.1. DYNAMIC_FLAGS**

- ACTIVE (бит 0): Связь активна и участвует в вычислениях
- REINFORCED (бит 1): Усилена недавней активацией
- DECAYING (бит 2): В процессе затухания
- SATURATED (бит 3): Достигла насыщения по силе
- DEPLETED (бит 4): Энергетически истощена
- RESONATING (бит 5): Находится в резонансе
- LOCKED (бит 6): Временно заблокирована
- PENDING_DELETE (бит 7): Помечена для удаления
- FROZEN (бит 8): Заморожена (не эволюционирует)
- MUTABLE (бит 9): Может изменять параметры
- IMMUTABLE (бит 10): Не может изменять параметры (противоречит MUTABLE)
- PERSISTENT (бит 11): Долговременная связь
- EPHEMERAL (бит 12): Временная связь
- OBSERVABLE (бит 13): Может быть наблюдаема
- HIDDEN (бит 14): Скрыта от наблюдения
- QUANTUM_COHERENT (бит 15): Сохраняет квантовую когерентность
- STATE_MODIFIERS (биты 16-31): Модификаторы состояния

---

## **7. ПРОСТРАНСТВЕННО-ВРЕМЕННЫЕ ПАРАМЕТРЫ**

### **7.1. TIME_VECTOR (float64)**

Кодирует 4-мерный временной вектор:
- Абсолютное время (нормализованное)
- Скорость изменения времени (dt)
- Ускорение изменения (d²t)
- Временная фаза (0-2π)

### **7.2. SPATIAL_CONTEXT_HASH**

32-битный хэш, вычисляемый как:
```
spatial_context = hash32(
    floor(x / grid_size),
    floor(y / grid_size),
    floor(z / grid_size),
    spatial_region_id,
    dimensional_context
)
```

### **7.3. SPATIAL_ANCHOR (X, Y, Z, W)**

Точки привязки в 4-мерном пространстве:
- X, Y, Z: Физические/семантические координаты
- W: Абстрактная координата (смысловая)

---

## **8. ЭНЕРГЕТИЧЕСКИЕ ПАРАМЕТРЫ**

### **8.1. ENERGY_CURRENT**

Текущая энергия связи. Может быть:
- Положительной: связь активирована, содержит энергию
- Нулевой: нейтральное состояние
- Отрицательной: ингибирующая связь (поглощает энергию)

### **8.2. ENERGY_CAPACITY**

Максимальная энергия, которую может содержать связь.
Определяется:
- TYPE_SYSTEM (типом связи)
- SEMANTIC_FLAGS (семантическими флагами)
- TOKEN_COUNT (количеством токенов)

### **8.3. TEMPERATURE**

Термодинамическая температура связи (0.0-1.0):
- 0.0: Детерминированное поведение
- 0.5: Умеренная стохастичность
- 1.0: Полностью случайное поведение

### **8.4. ENTROPY**

Энтропия состояния связи (0.0-1.0):
- 0.0: Полностью упорядоченное состояние
- 1.0: Максимально хаотичное состояние

---

## **9. МЕТАДАННЫЕ И КОНТРОЛЬ**

### **9.1. ACCESS_CONTROL**

Контроль доступа к связи:
- SECURITY_LEVEL (биты 0-7): Уровень безопасности (0-255)
- PERMISSION_FLAGS (биты 8-15): Права доступа
- OWNER_ID (биты 16-23): Идентификатор владельца
- GROUP_ID (биты 24-31): Идентификатор группы

### **9.2. VALIDATION_HASH**

Хэш для проверки целостности структуры.
Вычисляется как:
```
validation_hash = crc32(
    bytes[0..251]  // Все байты кроме CHECKSUM
)
```

### **9.3. CREATOR_SIGNATURE**

Цифровая подпись создателя связи.
Используется для:
- Аутентификации источника
- Контроля целостности
- Отслеживания происхождения

---

## **10. СТАТИСТИЧЕСКИЕ МЕТРИКИ**

### **10.1. STABILITY_INDEX**

Индекс стабильности связи (0.0-1.0):
- 0.0: Полностью нестабильная
- 1.0: Абсолютно стабильная

### **10.2. CONFIDENCE_LEVEL**

Уровень уверенности в существовании связи (0.0-1.0):
- 0.0: Сомнительная связь
- 1.0: Абсолютно достоверная

### **10.3. HEALTH_METRIC**

Метрика здоровья связи (0.0-1.0):
- 0.0: "Мёртвая" связь
- 1.0: Идеально здоровая

### **10.4. AGE_NORMALIZED**

Нормализованный возраст связи (0.0-1.0):
- 0.0: Только что создана
- 1.0: Максимально старая (по системным меркам)

### **10.5. UTILIZATION_RATE**

Коэффициент использования (0.0-1.0):
- 0.0: Никогда не используется
- 1.0: Постоянно активна

---

## **11. СЕМАНТИЧЕСКИЕ МЕТРИКИ**

### **11.1. RESONANCE_FACTOR**

Фактор резонанса с другими связями и контекстом:
- >1.0: Усиление в резонансе
- 1.0: Нейтрально
- <1.0: Ослабление

### **11.2. COUPLING_STRENGTH**

Сила связи с другими связями в сети:
- Определяет влияние на соседние связи
- Влияет на распространение активации

### **11.3. INFORMATION_DENSITY**

Информационная плотность связи:
- Высокая: Связь содержит много информации
- Низкая: Минимальная информационная нагрузка

### **11.4. SEMANTIC_ENTROPY**

Семантическая энтропия:
- Высокая: Неоднозначная, многозначная связь
- Низкая: Чётко определённая семантика

### **11.5. TEMPORAL_COHERENCE**

Временная когерентность:
- Высокая: Стабильна во времени
- Низкая: Временнáя нестабильность

### **11.6. SPATIAL_COHERENCE**

Пространственная когерентность:
- Высокая: Пространственно стабильна
- Низкая: Пространственная неоднородность

### **11.7. CAUSAL_STRENGTH**

Сила причинности:
- Высокая: Сильная причинно-следственная связь
- Низкая: Слабая или отсутствующая причинность

### **11.8. TELEOLOGICAL_WEIGHT**

Телеологический вес (целеполагание):
- Высокая: Сильная целевая направленность
- Низкая: Слабая или отсутствующая целенаправленность

---

## **12. СТРУКТУРНЫЕ СВЯЗИ**

### **12.1. HYPER_CONNECTION_INDEX**

Индекс в массиве гиперсвязей:
- 0: Не гиперсвязь
- >0: Позиция в массиве гиперсвязей

### **12.2. CLUSTER_MEMBERSHIP**

Идентификатор кластера:
- 0: Не принадлежит кластеру
- >0: ID кластера

### **12.3. META_CONNECTION_COUNT**

Количество мета-связей:
- Мета-связи соединяют не токены, а другие связи
- 0: Нет мета-связей
- >0: Количество мета-связей

---

## **13. УПРАВЛЕНИЕ ЖИЗНЕННЫМ ЦИКЛОМ**

### **13.1. EVOLUTION_COUNTER**

Счётчик эволюционных изменений:
- Увеличивается при каждом изменении параметров
- Используется для отслеживания истории изменений

### **13.2. UPDATE_SEQUENCE**

Последовательный номер обновления:
- Увеличивается при каждом обновлении связи
- Используется для разрешения конфликтов

### **13.3. CHECKSUM**

Контрольная сумма всей структуры:
- Проверка целостности данных
- Обнаружение повреждений

---

## **14. ИНВАРИАНТЫ И ПРАВИЛА**

### **14.1. Обязательные инварианты**

1. TOKEN_COUNT ≥ 2 и ≤ 8
2. CREATION_TIMESTAMP ≤ LAST_ACTIVATION_TIMESTAMP
3. 0.0 ≤ RIGIDITY_TENSOR ≤ 1.0
4. 0.0 ≤ TEMPERATURE ≤ 1.0
5. 0.0 ≤ ENTROPY ≤ 1.0
6. 0.0 ≤ COHERENCE ≤ 1.0
7. 0.0 ≤ HEALTH_METRIC ≤ 1.0
8. 0.0 ≤ CONFIDENCE_LEVEL ≤ 1.0
9. 0.0 ≤ STABILITY_INDEX ≤ 1.0
10. CHECKSUM == compute_checksum(bytes[0..251])

### **14.2. Консистентность типов**

1. Если IS_HYPER_CONNECTION == 1, то TOKEN_COUNT > 2
2. Если IS_QUANTUM_STATE == 1, то QUANTUM_STATE_FLAGS ≠ 0
3. Если IS_ENCRYPTED == 1, то ACCESS_CONTROL.SECURITY_LEVEL ≥ 3
4. Если IS_META_CONNECTION == 1, то META_CONNECTION_COUNT > 0

### **14.3. Семантические правила**

1. Если TYPE_CATEGORY ∈ {AXIOM, THEOREM, LAW}, то SEMANTIC_FLAGS.IMMUTABLE == 1
2. Если TYPE_CATEGORY == ANTONYM, то STRENGTH_VECTOR_W < 0 (отталкивание)
3. Если TYPE_CATEGORY == SYNONYM, то PREFERRED_DISTANCE ≈ 0.0
4. Если RHYTHM_PATTERN != 0, то FREQUENCY > 0.0

---

## **15. ФОРМАТ СЕРИАЛИЗАЦИИ**

### **15.1. Бинарный формат**

```
[HEADER: 16 байт]
    [MAGIC_ID: 8 байт] = "NGCONN5.0"
    [VERSION: 4 байта] = 0x05000000
    [HEADER_FLAGS: 4 байта]

[ДАННЫЕ: 108 байт]
    [Все остальные поля в порядке смещений]

[РЕЗЕРВ: 4 байта]
    [RESERVED: 4 байта] = 0x00000000
```

### **15.2. Порядок байтов**

- Little-endian для всех многобайтовых полей
- Естественное выравнивание полей
- Размер фиксированный: 128 байт

---

## **16. ЗАРЕЗЕРВИРОВАННЫЕ ОБЛАСТИ**

### **16.1. Зарезервированные поля**

- HEADER_FLAGS[6-31]
- SEMANTIC_FLAGS[7-15]
- TOKEN_ARRAY_OFFSET (используется при TOKEN_COUNT > 3)
- RESERVED_1 в различных секциях
- STATE_MODIFIERS в DYNAMIC_FLAGS
- QUANTUM_MODIFIERS в QUANTUM_STATE_FLAGS

### **16.2. Расширения**

Зарезервированные области могут использоваться для:
1. Дополнительных типов связей
2. Новых динамических флагов
3. Расширенных квантовых состояний
4. Специфичных доменных параметров
5. Экспериментальных функций

---

## **17. ВАЛИДАЦИЯ И ОШИБКИ**

### **17.1. Критические ошибки**

1. MAGIC_ID ≠ "NGCONN5.0" — неверный формат
2. CHECKSUM не совпадает — повреждение данных
3. TOKEN_COUNT < 2 или > 8 — невалидное количество токенов
4. CREATION_TIMESTAMP > LAST_ACTIVATION_TIMESTAMP — временная аномалия

### **17.2. Предупреждения**

1. HEALTH_METRIC < 0.1 — связь почти "мёртвая"
2. CONFIDENCE_LEVEL < 0.3 — низкая уверенность
3. STABILITY_INDEX < 0.2 — высокая нестабильность
4. UTILIZATION_RATE < 0.01 — практически не используется

---

## **18. РЕКОМЕНДАЦИИ ПО ИСПОЛЬЗОВАНИЮ**

### **18.1. Для обычных связей (2 токена)**

- Использовать базовую структуру
- TOKEN_COUNT = 2
- TOKEN_IDS содержат оба ID
- IS_HYPER_CONNECTION = 0

### **18.2. Для гиперсвязей (3-8 токенов)**

- IS_HYPER_CONNECTION = 1
- TOKEN_COUNT = количество токенов
- Первые 3 токена в TOKEN_IDS
- Остальные по TOKEN_ARRAY_OFFSET
- HYPER_CONNECTION_INDEX указывает на данные гиперсвязи

### **18.3. Для квантовых состояний**

- IS_QUANTUM_STATE = 1
- Установить соответствующие QUANTUM_STATE_FLAGS
- Использовать COHERENCE для управления декогеренцией
- ENTANGLEMENT_STRENGTH для запутанных состояний

---

**КОНЕЦ СПЕЦИФИКАЦИИ CONNECTION v5.0**

CONNECTION V5.0: "THE TENSION" (Вектор Напряжения)

**Философия:** Связь — это не просто линия. Это **Пружина** или **Труба**.

Она имеет натяжение (`tension`) и пропускную способность (`permeability`).

**Размер:** 64 Байта.



```Rust
#[repr(C, align(64))]
pub struct Tension {
    // --- ТОПОЛОГИЯ (16 Байт) ---
    pub source_id: u32,      // От кого (Sutra ID)
    pub target_id: u32,      // К кому (Sutra ID)
    pub domain_id: u16,      // В каком Домене эта связь существует?
    pub link_type: u16,      // (Synonym, Cause, Vertical_Drop...)
    pub flags: u32,          // (Active, Inhibited, Temporary...)

    // --- ДИНАМИКА (16 Байт) ---
    // Насколько сильно связь тянет (0.0 - 1.0)
    pub strength: f32,       
    // Текущее напряжение (стресс). Если > max, связь рвется.
    pub current_stress: f32, 
    // Длина пружины (идеальное расстояние)
    pub ideal_dist: f32,     
    // Коэф. упругости (как быстро возвращает)
    pub elasticity: f32,     

    // --- ШЛЮЗ (16 Байт) ---
    // Используется для Вертикальных связей (Лифтов)
    
    // Порог массы: Пропускать только если mass > X
    pub density_gate: u8,    
    // Порог температуры: Пропускать только если temp > Y
    pub thermal_gate: u8,    
    pub reserved_gate: [u8; 14],

    // --- МЕТАДАННЫЕ (16 Байт) ---
    pub created_at: u64,     // Tick ID
    pub last_active: u64,    // Tick ID (для затухания)
}
```
