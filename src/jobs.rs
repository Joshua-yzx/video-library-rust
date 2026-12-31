use crate::util::now_float;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Serialize, Clone, Debug)]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub status: String,
    pub done: i64,
    pub total: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub started_at: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<f64>,
}

#[derive(Default)]
struct JobInner {
    jobs: HashMap<String, Job>,
    order: Vec<String>,
    seq: i64,
    write_active: String,
    cancels: HashMap<String, Arc<AtomicBool>>,
}

pub struct JobManager {
    inner: Mutex<JobInner>,
}

pub type JobSet = Box<dyn Fn(i64, i64, &str) + Send + Sync>;
pub type JobFn = Box<dyn FnOnce(Arc<AtomicBool>, JobSet) -> Result<Value, String> + Send + 'static>;

impl JobManager {
    pub fn new() -> Arc<JobManager> {
        Arc::new(JobManager { inner: Mutex::new(JobInner::default()) })
    }

    pub fn start(self: &Arc<Self>, kind: &str, title: &str, total: i64, write: bool, f: JobFn) -> Result<Job, String> {
        let (id, cancel) = {
            let mut g = self.inner.lock().unwrap();
            if write && !g.write_active.is_empty() {
                return Err(format!("另一个写任务正在进行中：{}", g.write_active));
            }
            g.seq += 1;
            let id = format!("j{}", g.seq);
            let j = Job {
                id: id.clone(),
                kind: kind.to_string(),
                title: title.to_string(),
                status: "running".into(),
                done: 0,
                total,
                message: String::new(),
                result: None,
                error: None,
                started_at: now_float(),
                ended_at: None,
            };
            g.jobs.insert(id.clone(), j);
            g.order.push(id.clone());
            let cancel = Arc::new(AtomicBool::new(false));
            g.cancels.insert(id.clone(), cancel.clone());
            if write {
                g.write_active = title.to_string();
            }
            (id, cancel)
        };
        let job = self.get(&id).unwrap();
        let mgr = self.clone();
        let id2 = id.clone();
        let title2 = title.to_string();
        std::thread::spawn(move || {
            let id_for_patch = id2.clone();
            let mgr2 = mgr.clone();
            let set: JobSet = Box::new(move |done, total, msg| {
                mgr2.patch(&id_for_patch, done, total, msg);
            });
            let res = f(cancel.clone(), set);
            let canceled = cancel.load(Ordering::SeqCst);
            mgr.finish(&id2, write, &title2, res, canceled);
        });
        Ok(job)
    }

    pub fn list(&self) -> Vec<Job> {
        let g = self.inner.lock().unwrap();
        let start = g.order.len().saturating_sub(30);
        g.order[start..].iter().filter_map(|id| g.jobs.get(id).cloned()).collect()
    }

    pub fn get(&self, id: &str) -> Option<Job> {
        self.inner.lock().unwrap().jobs.get(id).cloned()
    }

    pub fn patch(&self, id: &str, done: i64, total: i64, msg: &str) {
        let mut g = self.inner.lock().unwrap();
        if let Some(j) = g.jobs.get_mut(id) {
            if done >= 0 {
                j.done = done;
            }
            if total >= 0 {
                j.total = total;
            }
            if !msg.is_empty() {
                j.message = msg.to_string();
            }
        }
    }

    fn finish(&self, id: &str, write: bool, title: &str, res: Result<Value, String>, canceled: bool) {
        let mut g = self.inner.lock().unwrap();
        if let Some(j) = g.jobs.get_mut(id) {
            j.ended_at = Some(now_float());
            if canceled {
                j.status = "canceled".into();
                j.error = Some("已取消".into());
            } else {
                match res {
                    Ok(v) => {
                        j.status = "done".into();
                        j.result = Some(v);
                    }
                    Err(e) => {
                        j.status = "failed".into();
                        j.error = Some(e);
                    }
                }
            }
        }
        if write && g.write_active == title {
            g.write_active.clear();
        }
        g.cancels.remove(id);
    }

    pub fn cancel(&self, id: &str) -> bool {
        let g = self.inner.lock().unwrap();
        match g.cancels.get(id) {
            Some(c) => {
                c.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    pub fn active_write(&self) -> String {
        self.inner.lock().unwrap().write_active.clone()
    }
}
