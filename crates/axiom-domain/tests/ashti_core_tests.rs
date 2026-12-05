// Тесты AshtiCore — 11-доменный фрактальный уровень Ashti_Core v2.0

use axiom_core::{Connection, Token};
use axiom_domain::AshtiCore;

fn make_token(sutra_id: u32, mass: u8, temp: u8) -> Token {
    let mut t = Token::new(sutra_id, 1, [0, 0, 0], 1);
    t.mass = mass;
    t.temperature = temp;
    t
}

// --- Инициализация ---

#[test]
fn test_new_creates_ready_core() {
    let core = AshtiCore::new(1);
    assert!(
        core.is_ready(),
        "все 11 доменов должны быть зарегистрированы"
    );
}

#[test]
fn test_level_id_preserved() {
    let core = AshtiCore::new(3);
    assert_eq!(core.level_id(), 3);
}

#[test]
fn test_two_cores_different_level_ids() {
    let c1 = AshtiCore::new(1);
    let c2 = AshtiCore::new(2);
    // level_id * 100 — пространства domain_id не пересекаются
    assert_ne!(c1.level_id(), c2.level_id());
}

// --- process() ---

#[test]
fn test_process_does_not_panic() {
    let mut core = AshtiCore::new(1);
    let token = make_token(42, 100, 128);
    let _ = core.process(token);
}

#[test]
fn test_slow_path_always_runs() {
    let mut core = AshtiCore::new(1);
    let token = make_token(1, 50, 100);
    let result = core.process(token);
    // ASHTI 1-8: ровно 8 результатов
    assert_eq!(
        result.slow_path.len(),
        8,
        "медленный путь должен вернуть результаты всех 8 ASHTI"
    );
}

#[test]
fn test_silence_no_reflex_on_empty_experience() {
    let mut core = AshtiCore::new(1);
    let token = make_token(7, 80, 120);
    let result = core.process(token);
    assert!(
        result.reflex.is_none(),
        "при пустой памяти рефлекса быть не должно"
    );
}

#[test]
fn test_consolidated_result_present() {
    let mut core = AshtiCore::new(1);
    let token = make_token(5, 60, 90);
    let result = core.process(token);
    assert!(
        result.consolidated.is_some(),
        "MAYA должна вернуть консолидированный результат"
    );
}

// --- Рефлекс после обучения ---

#[test]
fn test_reflex_after_training() {
    let mut core = AshtiCore::new(1);
    let token = make_token(10, 100, 200);

    // Добавляем след с высоким весом — выше порога рефлекса
    core.experience_mut().add_trace(token, 0.95, 1);

    let result = core.process(token);
    assert!(
        result.reflex.is_some(),
        "высокий weight должен дать рефлекс"
    );
}

#[test]
fn test_no_reflex_with_low_weight() {
    let mut core = AshtiCore::new(1);
    let token = make_token(10, 100, 200);

    // Добавляем след с низким весом — ниже порога рефлекса
    core.experience_mut().add_trace(token, 0.1, 1);

    let result = core.process(token);
    assert!(
        result.reflex.is_none(),
        "низкий weight не должен давать рефлекс"
    );
}

// --- apply_feedback ---

#[test]
fn test_apply_feedback_ok_for_existing_event() {
    let mut core = AshtiCore::new(1);
    let token = make_token(3, 70, 110);
    let result = core.process(token);

    // finalize_comparison для события, которое было создано при process
    let res = core.apply_feedback(result.event_id);
    assert!(
        res.is_ok(),
        "apply_feedback должен успешно завершиться для существующего event_id"
    );
}

#[test]
fn test_apply_feedback_err_for_unknown_event() {
    let mut core = AshtiCore::new(1);
    let res = core.apply_feedback(9999);
    assert!(
        res.is_err(),
        "apply_feedback для несуществующего event_id должен вернуть Err"
    );
}

// --- tick ---

#[test]
fn test_tick_does_not_panic() {
    let mut core = AshtiCore::new(1);
    for _ in 0..10 {
        core.tick();
    }
}

// --- state ---

#[test]
fn test_state_accessible_for_all_11_domains() {
    let core = AshtiCore::new(1);
    for i in 0..11 {
        assert!(core.state(i).is_some(), "state({i}) должен существовать");
    }
    assert!(core.state(11).is_none(), "state(11) должен быть None");
}

// --- reconcile_all ---

const LOGIC_DOMAIN: u16 = 106; // level_id(1) * 100 + role(6)

fn inject(core: &mut AshtiCore, domain_id: u16, sutra_id: u32) {
    let token = Token::new(sutra_id, domain_id, [0, 0, 0], sutra_id as u64);
    let _ = core.inject_token(domain_id, token);
}

#[test]
fn test_reconcile_no_panic_on_empty_core() {
    let mut core = AshtiCore::new(1);
    let pruned = core.reconcile_all();
    assert_eq!(pruned, 0);
}

#[test]
fn test_reconcile_prunes_orphaned_connections() {
    let mut core = AshtiCore::new(1);
    // Инжектируем токен sutra_id=1
    inject(&mut core, LOGIC_DOMAIN, 1);

    // Добавляем связь где target_id=999 не существует
    let idx = core.index_of(LOGIC_DOMAIN).unwrap();
    let orphan = Connection::new(1, 999, LOGIC_DOMAIN, 1);
    let _ = core.state_mut(idx).unwrap().add_connection(orphan);
    assert_eq!(core.state(idx).unwrap().connections.len(), 1);

    let pruned = core.reconcile_all();
    assert_eq!(pruned, 1, "осиротевшая связь должна быть удалена");
    assert_eq!(core.state(idx).unwrap().connections.len(), 0);
}

#[test]
fn test_reconcile_keeps_valid_connections() {
    let mut core = AshtiCore::new(1);
    inject(&mut core, LOGIC_DOMAIN, 10);
    inject(&mut core, LOGIC_DOMAIN, 20);

    let idx = core.index_of(LOGIC_DOMAIN).unwrap();
    let valid = Connection::new(10, 20, LOGIC_DOMAIN, 1);
    let _ = core.state_mut(idx).unwrap().add_connection(valid);

    let pruned = core.reconcile_all();
    assert_eq!(pruned, 0, "валидная связь не должна удаляться");
    assert_eq!(core.state(idx).unwrap().connections.len(), 1);
}

#[test]
fn test_reconcile_fixes_wrong_domain_id() {
    let mut core = AshtiCore::new(1);
    // Токен с неправильным domain_id
    let mut bad_token = Token::new(42, 999, [0, 0, 0], 1);
    bad_token.domain_id = 999; // неверный
    let idx = core.index_of(LOGIC_DOMAIN).unwrap();
    let _ = core.state_mut(idx).unwrap().add_token(bad_token);

    core.reconcile_all();

    // После reconcile domain_id должен совпадать с реальным доменом
    let fixed = core.state(idx).unwrap().tokens.last().unwrap();
    assert_eq!(
        fixed.domain_id, LOGIC_DOMAIN,
        "domain_id токена должен быть исправлен на реальный"
    );
}

#[test]
fn test_reconcile_does_not_remove_tokens() {
    let mut core = AshtiCore::new(1);
    inject(&mut core, LOGIC_DOMAIN, 5);
    inject(&mut core, LOGIC_DOMAIN, 6);

    core.reconcile_all();

    assert_eq!(
        core.token_count(LOGIC_DOMAIN),
        2,
        "reconcile не должен удалять живые токены"
    );
}

// ─── Очистка Майи: внимание и отпускание (AXMONE, spec-one-token шаг 6) ─────

#[test]
fn release_unattended_keeps_locked_and_recent_drops_stale_with_links() {
    use axiom_core::{Connection, Token, STATE_ACTIVE, STATE_LOCKED};
    let mut core = AshtiCore::new(1);
    let maya = 110u16;
    let mk = |id: u32, event: u64, state: u8| {
        let mut t = Token::new(id, maya, [0, 0, 0], event);
        t.state = state;
        t
    };
    core.inject_token(maya, mk(1, 5, STATE_ACTIVE)).unwrap(); // старый — уходит
    core.inject_token(maya, mk(2, 50, STATE_ACTIVE)).unwrap(); // свежий — остаётся
    core.inject_token(maya, mk(3, 1, STATE_LOCKED)).unwrap(); // запертый — остаётся
    core.inject_connection(maya, Connection::new(1, 2, maya, 6))
        .unwrap();
    core.inject_connection(maya, Connection::new(2, 3, maya, 51))
        .unwrap();

    assert_eq!(core.release_unattended(maya, 10), 1);
    let ids: Vec<u32> = core
        .state(core.index_of(maya).unwrap())
        .unwrap()
        .tokens
        .iter()
        .map(|t| t.sutra_id)
        .collect();
    assert_eq!(ids, vec![2, 3]);
    assert_eq!(
        core.state(core.index_of(maya).unwrap())
            .unwrap()
            .connections
            .len(),
        1,
        "связь отпущенного ушла"
    );

    // Внимание продлевает жизнь: после touch токен 2 переживает отметку 60.
    assert_eq!(core.touch_token(maya, 2, 70), None, "не спал — индекса нет");
    assert_eq!(core.release_unattended(maya, 60), 0);
    assert_eq!(core.touch_token(maya, 3, 80), None, "запертый не трогается");
}

#[test]
fn remove_views_keeps_sutra_and_drops_view_links() {
    use axiom_core::{Connection, Token};
    let mut core = AshtiCore::new(1);
    core.inject_token(100, Token::new(7, 100, [0, 0, 0], 1)).unwrap();
    core.inject_token(110, Token::new(7, 110, [0, 0, 0], 1)).unwrap();
    core.inject_token(110, Token::new(8, 110, [0, 0, 0], 1)).unwrap();
    core.inject_token(103, Token::new(7, 103, [0, 0, 0], 1)).unwrap();
    core.inject_connection(110, Connection::new(7, 8, 110, 2)).unwrap();
    assert_eq!(core.remove_views(7), 2, "Майя и точка ASHTI");
    assert!(core.find_token_by_sutra_id(100, 7).is_some(), "Сутра не трогается");
    assert!(core.find_token_by_sutra_id(110, 8).is_some(), "чужой взгляд остаётся");
    assert_eq!(core.state(core.index_of(110).unwrap()).unwrap().connections.len(), 0);
}

/// Сирота — связь, у конца которой нет сущности на уровне. Связь между доменами
/// (роли кадра в опыте → участник во взгляде Майи) переживает сверку.
#[test]
fn reconcile_keeps_cross_domain_links_drops_true_orphans() {
    use axiom_core::{Connection, Token};
    use std::collections::HashSet;
    let mut core = AshtiCore::new(1);
    core.inject_token(109, Token::new(50, 109, [0, 0, 0], 1)).unwrap(); // якорь кадра в опыте
    core.inject_token(110, Token::new(7, 110, [0, 0, 0], 1)).unwrap(); // участник — взгляд в Майе
    core.inject_connection(109, Connection::new(50, 7, 109, 2)).unwrap(); // роль: участник в другом домене
    core.inject_connection(109, Connection::new(50, 8, 109, 3)).unwrap(); // участник 8 — только в приёмной
    core.inject_connection(109, Connection::new(50, 9, 109, 4)).unwrap(); // 9 — нигде: сирота
    let exp = core.index_of(109).unwrap();
    let targets = |core: &AshtiCore| -> Vec<u32> {
        let mut t: Vec<u32> = core.state(exp).unwrap().connections.iter().map(|c| c.target_id).collect();
        t.sort();
        t
    };

    assert_eq!(core.reconcile_all_with(&HashSet::from([8])), 1, "ушла одна сирота");
    assert_eq!(targets(&core), vec![7, 8]);
    assert_eq!(core.reconcile_all(), 1, "без приёмной 8 — сирота");
    assert_eq!(targets(&core), vec![7]);
}
