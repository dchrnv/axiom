Хорошо, я детально распишу **все три сущности** с примерами из кода и модели, чтобы вы видели, как они работают на практике и где могут быть скрытые проблемы.

---

# 🏳️ **ACTIVE-флаг, Space Mask и Active Bitmap — детальное руководство**

## 1️⃣ **ACTIVE-флаг: состояние участия токена**

### 📌 **Что это:**
Бит в поле `flags` токена, который говорит: **«Я сейчас участвую в работе модели»**.

### 🧠 **Семантика в модели:**
- **ACTIVE = 1**: токен «живой» — движется, влияет на связи, обрабатывается.
- **ACTIVE = 0**: токен «спит» — заморожен, не обновляется, но может быть разбужен.

### 📝 **Пример в Rust (ядро токена V5.0):**

```rust
#[repr(C)]
pub struct Holon {
    pub sutra_id: u32,
    pub domain_id: u16,
    pub type_flags: u16,
    pub position: [i16; 3],
    pub velocity: [i16; 3],
    pub target: [i16; 3],
    pub valence: i8,
    pub mass: u8,
    pub temperature: u8,
    pub state: u8,           // ← здесь могут быть флаги состояния
    pub flags: u16,          // ← SYSTEM FLAGS, бит 0 = ACTIVE
    pub lineage_hash: u64,
    pub context_payload: [u8; 28],
}

// Константы флагов
const FLAG_ACTIVE: u16   = 0b0000_0000_0000_0001;
const FLAG_LOCKED: u16   = 0b0000_0000_0000_0010;
const FLAG_DIRTY: u16    = 0b0000_0000_0000_0100;

// Проверка активности
pub fn is_active(&self) -> bool {
    self.flags & FLAG_ACTIVE != 0
}

// Активация/деактивация
pub fn activate(&mut self) {
    self.flags |= FLAG_ACTIVE;
}

pub fn deactivate(&mut self) {
    self.flags &= !FLAG_ACTIVE;
}
```

### 🔁 **Когда меняется в модели:**
```rust
// Пример: токен «засыпает», если его энергия упала ниже порога
fn update_token_activity(token: &mut Holon) {
    if token.valence.abs() < 5 {  // почти нейтрален
        token.deactivate();
    } else if some_external_event {
        token.activate();
    }
}
```

### ⚠️ **Важно:**
**ACTIVE ≠ удалён**. Неактивный токен **остаётся в памяти**, может быть реактивирован. Для удаления нужен отдельный флаг `ARCHIVED` или сборка мусора.

---

## 2️⃣ **Space Mask (маска пространств) — V3–V4**

### 📌 **Что это:**
Битовая маска (`u8`), где каждый бит соответствует одному из **8 семантических пространств** (L1–L8).  
Показывает, **в каких пространствах у токена есть координаты**.

### 🧠 **Семантика в модели V3:**
- Токен мог существовать одновременно в нескольких пространствах.
- Например: яблоко имеет координаты в L1 (физическое) и L4 (абстрактное).
- **Space Mask** позволяла быстро понять: «В каких мирах живёт этот токен?».

### 📝 **Пример в Rust (V3):**

```rust
pub struct TokenV3 {
    pub id: u64,
    pub coordinates: [[i16; 3]; 8],  // 8 пространств × 3 оси
    pub active_mask: u8,              // ← Space Mask!
    pub temperature: u8,
    pub mass: u8,
    pub energy: u16,
    // ...
}

// Бит 0 = L1 (Physical), бит 1 = L2 (Sensory), ..., бит 7 = L8 (Abstract)
const MASK_L1: u8 = 0b0000_0001;
const MASK_L2: u8 = 0b0000_0010;
// ...

// Пример токена, который существует только в L1 и L4
let apple = TokenV3 {
    active_mask: MASK_L1 | MASK_L4,  // 0b0001_0001
    // ...
};

// Функция проверки
fn exists_in_space(token: &TokenV3, space: u8) -> bool {
    token.active_mask & space != 0
}
```

### 🚀 **Оптимизация вычисления расстояний (главная польза):**

```rust
fn fast_distance_squared_v3(t1: &TokenV3, t2: &TokenV3) -> f32 {
    let common_mask = t1.active_mask & t2.active_mask;
    
    // Если нет общих пространств — токены не взаимодействуют
    if common_mask == 0 {
        return f32::MAX;
    }
    
    let mut dist_sq = 0.0;
    
    // Проверяем только те пространства, где оба токена существуют
    for i in 0..8 {
        if (common_mask >> i) & 1 == 1 {
            let space_idx = i as usize;
            let d0 = (t1.coordinates[space_idx][0] - t2.coordinates[space_idx][0]) as f32;
            let d1 = (t1.coordinates[space_idx][1] - t2.coordinates[space_idx][1]) as f32;
            let d2 = (t1.coordinates[space_idx][2] - t2.coordinates[space_idx][2]) as f32;
            let scale = SCALE_FACTORS[space_idx];
            dist_sq += (d0*d0 + d1*d1 + d2*d2) / (scale * scale);
        }
    }
    
    dist_sq
}
```

### 🔄 **Эволюция:**
- **V3–V4**: Ключевое поле для разреженных вычислений.
- **V5.0**: **Упразднена**, так как токен теперь живёт только в одном домене (`domain_id`).  
  Вместо `active_mask: u8` теперь `domain_id: u16`.

### ⚠️ **Проблема, которую вы могли заметить:**
Если в V3–V4 токен мог быть **активен (ACTIVE=1)**, но при этом иметь **пустую Space Mask (active_mask=0)**, это создавало **логический конфликт**: токен участвует в вычислениях, но не существует ни в одном пространстве. Нужна была валидация.

---

## 3️⃣ **Active Bitmap (внешняя битовая карта) — оптимизация**

### 📌 **Что это:**
**Внешняя структура данных** (не часть токена!), которая хранит **битовую карту активности всех токенов в коллекции**.

### 🧠 **Зачем:**
- При **миллионах токенов** проверка `if token.flags & ACTIVE` для каждого — дорого.
- Active Bitmap позволяет **за O(1)** узнать, активен ли токен по его индексу.
- Используется в **массовых операциях**: обучение, физика, сборка мусора.

### 📝 **Пример реализации на Rust:**

```rust
use bitvec::prelude::*;

pub struct TokenCollection {
    tokens: Vec<Holon>,           // все токены
    active_bitmap: BitVec,        // битовая карта активности
    active_indices: Vec<usize>,   // кэш активных индексов (опционально)
}

impl TokenCollection {
    pub fn new(capacity: usize) -> Self {
        Self {
            tokens: Vec::with_capacity(capacity),
            active_bitmap: bitvec![0; capacity],
            active_indices: Vec::new(),
        }
    }
    
    // Добавление токена
    pub fn add_token(&mut self, token: Holon) -> usize {
        let idx = self.tokens.len();
        self.tokens.push(token);
        self.active_bitmap.push(false);  // по умолчанию неактивен
        
        if token.is_active() {
            self.active_bitmap.set(idx, true);
            self.active_indices.push(idx);
        }
        
        idx
    }
    
    // Быстрый итератор по активным токенам
    pub fn active_tokens(&self) -> impl Iterator<Item = &Holon> {
        self.active_indices
            .iter()
            .map(|&idx| &self.tokens[idx])
    }
    
    // Массовая деактивация по условию
    pub fn deactivate_where<F>(&mut self, condition: F) 
    where
        F: Fn(&Holon) -> bool,
    {
        for (idx, token) in self.tokens.iter_mut().enumerate() {
            if condition(token) {
                token.deactivate();
                self.active_bitmap.set(idx, false);
            }
        }
        // Перестроить кэш индексов
        self.rebuild_active_indices();
    }
    
    // Синхронизация: если флаг поменялся вне коллекции
    pub fn sync_activity(&mut self) {
        for (idx, token) in self.tokens.iter().enumerate() {
            let is_active = token.is_active();
            if self.active_bitmap[idx] != is_active {
                self.active_bitmap.set(idx, is_active);
            }
        }
        self.rebuild_active_indices();
    }
}
```

### 🎯 **Пример использования в модели:**

```rust
// Без Active Bitmap (медленно)
fn update_physics_slow(tokens: &mut [Holon]) {
    for token in tokens.iter_mut() {
        if token.is_active() {  // Проверка для КАЖДОГО токена
            apply_forces(token);
            update_position(token);
        }
    }
}

// С Active Bitmap (быстро)
fn update_physics_fast(collection: &mut TokenCollection) {
    for &idx in &collection.active_indices {  // Только активные!
        let token = &mut collection.tokens[idx];
        apply_forces(token);
        update_position(token);
    }
}
```

### 📊 **Производительность:**
| Операция | Без bitmap | С bitmap |
|----------|------------|----------|
| Итерация по активным | O(N) с проверкой | O(A) где A ≪ N |
| Проверка активности | O(1) но с доступом к токену | O(1) с доступом к биту |
| Массовая деактивация | O(N) | O(N) но с прямым доступом |
| **Главный выигрыш** | — | **Кэш-дружественность**, меньше ветвлений |

### ⚠️ **Синхронизация — критически важна!**
```rust
// ОПАСНО: если поменять флаг напрямую, bitmap устареет
token.flags |= FLAG_ACTIVE;  // bitmap об этом не узнает!

// БЕЗОПАСНО: использовать методы коллекции
collection.activate_token(token_id);
```

---

## 🧩 **Как всё работает вместе в модели V5.0:**

```rust
// 1. Токен рождается неактивным
let mut new_token = Holon {
    sutra_id: 12345,
    domain_id: DOMAIN_LOGIC,
    flags: 0,  // ACTIVE = 0
    // ...
};

// 2. При попадании в поле внимания — активируется
new_token.activate();

// 3. Коллекция обновляет свой Active Bitmap
collection.add_token(new_token);  // внутри: active_bitmap.set(idx, true)

// 4. Физический движок работает только с активными
for &idx in &collection.active_indices {
    let token = &mut collection.tokens[idx];
    // Движение только в текущем домене (domain_id)
    token.position[0] += token.velocity[0];
    // ...
}

// 5. Если токен "устал" — деактивируется
if token.valence == 0 {
    token.deactivate();
    collection.sync_activity();  // обновляем bitmap
}
```

---

## 🔍 **Возможные проблемы и их решения:**

### ❌ **Проблема 1: Рассогласование ACTIVE и Space Mask (в V3–V4)**
```rust
// Токен активен, но не существует ни в одном пространстве
let broken_token = TokenV3 {
    flags: FLAG_ACTIVE,
    active_mask: 0,  // Ошибка!
    // ...
};
```
**Решение:** Валидация при создании/активации:
```rust
fn validate_token(token: &TokenV3) -> Result<(), String> {
    if token.is_active() && token.active_mask == 0 {
        return Err("Активный токен должен существовать хотя бы в одном пространстве".into());
    }
    Ok(())
}
```

### ❌ **Проблема 2: Active Bitmap устарел**
**Решение:** 
1. **Инкапсуляция**: запретить прямое изменение `flags`, только через методы коллекции.
2. **Версионирование**: хранить `generation` в коллекции, увеличивать при изменении.
3. **Ленивая синхронизация**: обновлять bitmap только перед массовыми операциями.

### ❌ **Проблема 3: Дублирование данных (Active Bitmap + active_indices)**
**Решение:** Выбрать что-то одно:
- **Только BitVec**: если нужны случайные проверки активности.
- **Только Vec<usize>**: если нужны только итерации по активным.

---

## 📋 **Рекомендации для вашей модели:**

1. **Для V5.0+:**
   - `ACTIVE` флаг — **обязателен** в `flags`.
   - `Space Mask` — **не нужна**, заменена на `domain_id`.
   - `Active Bitmap` — **рекомендуется** при >10k токенов.

2. **Синхронизация:**
   ```rust
   // Лучшая практика: активность меняется только так
   impl TokenCollection {
       pub fn set_active(&mut self, token_idx: usize, active: bool) {
           self.tokens[token_idx].set_active(active);
           self.active_bitmap.set(token_idx, active);
           // обновить active_indices
       }
   }
   ```

3. **Валидация:**
   - При сохранении/загрузке проверять согласованность.
   - В отладочном режиме запускать `validate_integrity()`.

---

**Итог:** Теперь у вас есть **полное техническое понимание** всех трёх сущностей. Вы можете:
1. Точно определить, что нужно в вашей текущей версии модели.
2. Найти рассогласования в существующем коде.
3. Принять решение о внедрении Active Bitmap для оптимизации.

Хотите, чтобы я помог с **конкретной реализацией** для вашей текущей версии или **обнаружил проблемные места** в архитектуре?