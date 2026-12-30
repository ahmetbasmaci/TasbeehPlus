//! Guided sequential dhikr queues (post-prayer, morning, evening, Friday).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueStepTemplate {
    pub dhikr_key: String,
    pub phrase: String,
    pub target: i64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueTemplate {
    pub id: String,
    pub title: String,
    pub description: String,
    pub steps: Vec<QueueStepTemplate>,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueStepState {
    pub dhikr_id: i64,
    pub dhikr_key: String,
    pub phrase: String,
    pub count: i64,
    pub target: i64,
    pub source: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveQueueSession {
    pub queue_id: String,
    pub title: String,
    pub current_step: usize,
    pub steps: Vec<QueueStepState>,
    pub completed: bool,
}

impl ActiveQueueSession {
    /// Applies `delta` counts to the current step (when matching `dhikr_id`) and advances
    /// automatically when a step reaches its target. Returns `(step_completed, queue_completed)`.
    pub fn record_hit(&mut self, dhikr_id: i64, delta: i64) -> (bool, bool) {
        if self.completed || delta <= 0 {
            return (false, false);
        }
        let Some(step) = self.steps.get_mut(self.current_step) else {
            return (false, false);
        };
        if step.dhikr_id != dhikr_id {
            return (false, false);
        }
        step.count = (step.count + delta).min(step.target);
        if step.count < step.target {
            return (false, false);
        }
        step.done = true;
        if let Some(next_idx) = self.steps.iter().position(|s| !s.done) {
            self.current_step = next_idx;
            (true, false)
        } else {
            self.completed = true;
            (true, true)
        }
    }

    pub fn current_dhikr_id(&self) -> Option<i64> {
        if self.completed {
            return None;
        }
        self.steps.get(self.current_step).map(|s| s.dhikr_id)
    }

    pub fn skip_step(&mut self) {
        if self.completed || self.steps.is_empty() {
            return;
        }
        if let Some(step) = self.steps.get_mut(self.current_step) {
            step.done = true;
        }
        if let Some(next_idx) = self.steps.iter().position(|s| !s.done) {
            self.current_step = next_idx;
        } else {
            self.completed = true;
        }
    }
}

pub fn builtin_queues() -> Vec<QueueTemplate> {
    vec![
        QueueTemplate {
            id: "post_prayer".to_string(),
            title: "أذكار ما بعد الصلاة المفروضة".to_string(),
            description: "الاستغفار ثلاثاً ثم التسبيح والتحميد والتكبير (33/33/33) وختم المئة بالتهليل.".to_string(),
            is_custom: false,
            steps: vec![
                QueueStepTemplate {
                    dhikr_key: "astaghfirullah".to_string(),
                    phrase: "أستغفر الله وأتوب إليه".to_string(),
                    target: 3,
                    source: "صحيح مسلم (591)".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "subhanallah".to_string(),
                    phrase: "سبحان الله".to_string(),
                    target: 33,
                    source: "صحيح مسلم (597)".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "alhamdulillah".to_string(),
                    phrase: "الحمد لله".to_string(),
                    target: 33,
                    source: "صحيح مسلم (597)".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "allahuakbar".to_string(),
                    phrase: "الله أكبر".to_string(),
                    target: 33,
                    source: "صحيح مسلم (597)".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "tahlil_complete".to_string(),
                    phrase: "لا إله إلا الله وحده لا شريك له له الملك وله الحمد وهو على كل شيء قدير".to_string(),
                    target: 1,
                    source: "صحيح مسلم (597)".to_string(),
                },
            ],
        },
        QueueTemplate {
            id: "morning_evening".to_string(),
            title: "ورد الصباح والمساء المختصر".to_string(),
            description: "مجموعة مختصرة بالصوت: رضيت بالله رباً، التهليل، الحوقلة، والصلاة على النبي ﷺ.".to_string(),
            is_custom: false,
            steps: vec![
                QueueStepTemplate {
                    dhikr_key: "subhanallah_wabihamdihi".to_string(),
                    phrase: "سبحان الله وبحمده".to_string(),
                    target: 100,
                    source: "صحيح مسلم (2692)".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "salat_ala_nabi".to_string(),
                    phrase: "اللهم صل وسلم على نبينا محمد".to_string(),
                    target: 10,
                    source: "صحيح مسلم (408)".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "tahlil_complete".to_string(),
                    phrase: "لا إله إلا الله وحده لا شريك له له الملك وله الحمد وهو على كل شيء قدير".to_string(),
                    target: 10,
                    source: "متفق عليه".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "hawqala".to_string(),
                    phrase: "لا حول ولا قوة إلا بالله العلي العظيم".to_string(),
                    target: 10,
                    source: "متفق عليه".to_string(),
                },
            ],
        },
        QueueTemplate {
            id: "friday_wird".to_string(),
            title: "سلسلة يوم الجمعة".to_string(),
            description: "الإكثار من الصلاة على النبي ﷺ مع الاستغفار والباقيات الصالحات.".to_string(),
            is_custom: false,
            steps: vec![
                QueueStepTemplate {
                    dhikr_key: "salat_ala_nabi".to_string(),
                    phrase: "اللهم صل وسلم على نبينا محمد".to_string(),
                    target: 100,
                    source: "سنن أبي داود (1047) — صحيح".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "astaghfirullah".to_string(),
                    phrase: "أستغفر الله وأتوب إليه".to_string(),
                    target: 100,
                    source: "صحيح مسلم (2702)".to_string(),
                },
                QueueStepTemplate {
                    dhikr_key: "subhanallah_wabihamdihi".to_string(),
                    phrase: "سبحان الله وبحمده".to_string(),
                    target: 33,
                    source: "متفق عليه".to_string(),
                },
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_session_advances_steps_and_completes_cleanly() {
        let mut session = ActiveQueueSession {
            queue_id: "post_prayer".into(),
            title: "أذكار ما بعد الصلاة".into(),
            current_step: 0,
            steps: vec![
                QueueStepState {
                    dhikr_id: 1,
                    dhikr_key: "astaghfirullah".into(),
                    phrase: "أستغفر الله".into(),
                    count: 0,
                    target: 2,
                    source: String::new(),
                    done: false,
                },
                QueueStepState {
                    dhikr_id: 2,
                    dhikr_key: "subhanallah".into(),
                    phrase: "سبحان الله".into(),
                    count: 0,
                    target: 1,
                    source: String::new(),
                    done: false,
                },
            ],
            completed: false,
        };

        assert_eq!(session.record_hit(99, 1), (false, false));
        assert_eq!(session.record_hit(1, 1), (false, false));
        assert_eq!(session.current_step, 0);
        assert_eq!(session.record_hit(1, 1), (true, false));
        assert_eq!(session.current_step, 1);
        assert_eq!(session.record_hit(2, 1), (true, true));
        assert!(session.completed);
    }
}
