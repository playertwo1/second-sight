//! Consolidador de eventos em intervalos sem sobreposição (`AC09`, `SPEC.md` §5).
//!
//! - Ordenação monotônica estrita e proibição de sobreposição (`end_ms > start_ms`).
//! - Debounce configurável (`DEFAULT_DEBOUNCE_MS = 1_000`) para oscilações curtas.
//! - Fusão de intervalos contíguos com mesmo `(session_id, app_id, state, quality)`.
//! - Lacunas preenchidas como `ActivityState::Unobserved` com `app_id = None` e
//!   `ObservationQuality::Gap` — jamais estende o app anterior sobre a lacuna.

use std::collections::HashMap;

use second_sight_core::{
    ActivityInterval, ActivityState, DomainError, Intervalizer, MinimumActivityEvent,
    ObservationQuality, OpaqueAppId, DEFAULT_DEBOUNCE_MS,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
struct SessionBuffer {
    pending: Option<ActivityInterval>,
    candidate: Option<ActivityInterval>,
    last_end_ms: Option<u64>,
}

impl SessionBuffer {
    fn new() -> Self {
        Self {
            pending: None,
            candidate: None,
            last_end_ms: None,
        }
    }
}

/// Implementação determinística de [`Intervalizer`] para o núcleo local.
#[derive(Debug, Clone)]
pub struct SessionIntervalizer {
    debounce_ms: u64,
    buffers: HashMap<Uuid, SessionBuffer>,
}

impl Default for SessionIntervalizer {
    fn default() -> Self {
        Self::new(DEFAULT_DEBOUNCE_MS)
    }
}

impl SessionIntervalizer {
    /// Cria um novo consolidado com o limiar de debounce especificado (em ms).
    #[must_use]
    pub fn new(debounce_ms: u64) -> Self {
        Self {
            debounce_ms,
            buffers: HashMap::new(),
        }
    }

    /// Retorna o debounce configurado em milissegundos.
    #[must_use]
    pub const fn debounce_ms(&self) -> u64 {
        self.debounce_ms
    }
}

fn validate_event(event: &MinimumActivityEvent) -> Result<(), DomainError> {
    if event.end_ms <= event.start_ms {
        return Err(DomainError::invalid_input(
            "intervalo inválido: end_ms deve ser maior que start_ms",
        ));
    }
    if event.state == ActivityState::Unobserved && event.app_id.is_some() {
        return Err(DomainError::denied_scope(
            "intervalo não observado não pode conter identidade de app",
        ));
    }
    if event.state == ActivityState::Active && event.app_id.is_none() {
        return Err(DomainError::invalid_input(
            "intervalo ativo exige identificador opaco de app",
        ));
    }
    Ok(())
}

fn same_merge_key(
    a: &ActivityInterval,
    session_id: Uuid,
    app_id: Option<OpaqueAppId>,
    state: ActivityState,
    quality: ObservationQuality,
) -> bool {
    a.session_id == session_id && a.app_id == app_id && a.state == state && a.quality == quality
}

fn make_gap(session_id: Uuid, start_ms: u64, end_ms: u64) -> ActivityInterval {
    ActivityInterval {
        id: Uuid::new_v4(),
        session_id,
        app_id: None,
        start_ms,
        end_ms,
        state: ActivityState::Unobserved,
        quality: ObservationQuality::Gap,
    }
}

fn make_interval(
    session_id: Uuid,
    app_id: Option<OpaqueAppId>,
    start_ms: u64,
    end_ms: u64,
    state: ActivityState,
    quality: ObservationQuality,
) -> ActivityInterval {
    ActivityInterval {
        id: Uuid::new_v4(),
        session_id,
        app_id,
        start_ms,
        end_ms,
        state,
        quality,
    }
}

fn push_or_merge(emitted: &mut Vec<ActivityInterval>, iv: ActivityInterval) {
    if let Some(last) = emitted.last_mut() {
        if last.session_id == iv.session_id
            && last.app_id == iv.app_id
            && last.state == iv.state
            && last.quality == iv.quality
            && last.end_ms == iv.start_ms
        {
            last.end_ms = iv.end_ms;
            return;
        }
    }
    emitted.push(iv);
}

impl Intervalizer for SessionIntervalizer {
    fn accept(
        &mut self,
        event: MinimumActivityEvent,
    ) -> Result<Vec<ActivityInterval>, DomainError> {
        validate_event(&event)?;

        let buf = self
            .buffers
            .entry(event.session_id)
            .or_insert_with(SessionBuffer::new);

        let mut start_ms = event.start_ms;
        let end_ms = event.end_ms;

        // Previne sobreposição cortando início parcial ou rejeitando evento retroativo.
        if let Some(last_end) = buf.last_end_ms {
            if end_ms <= last_end {
                return Err(DomainError::invalid_input(
                    "evento retroativo ou totalmente sobreposto rejeitado",
                ));
            }
            if start_ms < last_end {
                start_ms = last_end;
            }
        }

        let mut emitted = Vec::new();
        let duration = end_ms - start_ms;

        // Trata eventual lacuna entre o último instante conhecido e o novo evento,
        // fundindo lacunas contíguas sem estender app anterior.
        if let Some(last_end) = buf.last_end_ms {
            if start_ms > last_end {
                let mut gap = make_gap(event.session_id, last_end, start_ms);
                if let Some(c) = buf.candidate.take() {
                    let c_gap = make_gap(c.session_id, c.start_ms, c.end_ms);
                    if c_gap.end_ms == gap.start_ms {
                        gap.start_ms = c_gap.start_ms;
                    } else {
                        push_or_merge(&mut emitted, c_gap);
                    }
                }
                if let Some(p) = buf.pending.take() {
                    if same_merge_key(&p, gap.session_id, gap.app_id, gap.state, gap.quality)
                        && p.end_ms == gap.start_ms
                    {
                        gap.start_ms = p.start_ms;
                    } else {
                        push_or_merge(&mut emitted, p);
                    }
                }
                buf.pending = Some(gap);
                buf.last_end_ms = Some(start_ms);
            }
        }

        // Caso 1: há um candidato em debounce (troca curta aguardando confirmação).
        if let Some(mut cand) = buf.candidate.take() {
            if same_merge_key(
                &cand,
                event.session_id,
                event.app_id,
                event.state,
                event.quality,
            ) && cand.end_ms == start_ms
            {
                cand.end_ms = end_ms;
                buf.last_end_ms = Some(end_ms);
                if cand.end_ms - cand.start_ms >= self.debounce_ms {
                    if let Some(p) = buf.pending.take() {
                        push_or_merge(&mut emitted, p);
                    }
                    buf.pending = Some(cand);
                } else {
                    buf.candidate = Some(cand);
                }
                return Ok(emitted);
            }

            // Oscilação não confirmou: descarta identidade curta e mantém/funde
            // lacuna anônima como pending para impedir que o próximo evento curto
            // (< debounce_ms) vire Active indevidamente.
            let mut gap = make_gap(cand.session_id, cand.start_ms, cand.end_ms);
            if let Some(p) = buf.pending.take() {
                if same_merge_key(&p, gap.session_id, gap.app_id, gap.state, gap.quality)
                    && p.end_ms == gap.start_ms
                {
                    gap.start_ms = p.start_ms;
                } else {
                    push_or_merge(&mut emitted, p);
                }
            }
            buf.pending = Some(gap);
        }

        // Caso 2: continuação contígua do intervalo pendente.
        if let Some(ref mut p) = buf.pending {
            if same_merge_key(
                p,
                event.session_id,
                event.app_id,
                event.state,
                event.quality,
            ) && p.end_ms == start_ms
            {
                p.end_ms = end_ms;
                buf.last_end_ms = Some(end_ms);
                return Ok(emitted);
            }
        }

        // Caso 3: evento diferente do pendente.
        let needs_debounce = self.debounce_ms > 0
            && buf.pending.is_some()
            && event.state == ActivityState::Active
            && duration < self.debounce_ms;

        if needs_debounce {
            buf.candidate = Some(make_interval(
                event.session_id,
                event.app_id,
                start_ms,
                end_ms,
                event.state,
                event.quality,
            ));
            buf.last_end_ms = Some(end_ms);
            return Ok(emitted);
        }

        if let Some(p) = buf.pending.take() {
            push_or_merge(&mut emitted, p);
        }

        buf.pending = Some(make_interval(
            event.session_id,
            event.app_id,
            start_ms,
            end_ms,
            event.state,
            event.quality,
        ));
        buf.last_end_ms = Some(end_ms);

        Ok(emitted)
    }

    fn flush(&mut self, session_id: Uuid, end_ms: u64) -> Vec<ActivityInterval> {
        let Some(mut buf) = self.buffers.remove(&session_id) else {
            return Vec::new();
        };

        let mut emitted = Vec::new();

        if let Some(mut p) = buf.pending.take() {
            if p.end_ms > end_ms {
                if end_ms > p.start_ms {
                    p.end_ms = end_ms;
                    push_or_merge(&mut emitted, p);
                }
            } else {
                push_or_merge(&mut emitted, p);
            }
        }

        if let Some(c) = buf.candidate.take() {
            let capped_end = c.end_ms.min(end_ms);
            if capped_end > c.start_ms {
                push_or_merge(&mut emitted, make_gap(c.session_id, c.start_ms, capped_end));
            }
        }

        if let Some(last_end) = buf.last_end_ms {
            if end_ms > last_end {
                push_or_merge(&mut emitted, make_gap(session_id, last_end, end_ms));
            }
        }

        emitted
    }
}
