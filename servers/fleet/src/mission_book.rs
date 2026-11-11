//! The missions a fleet holds, in the order they came in, with each task found
//! by its id without reading every mission.
//!
//! The fleet asks which mission a task is of, and for the task itself, many times
//! a tick: for each waiting task, each robot's report, each task event. Read
//! mission by mission, that grows with the tasks asked for times the missions
//! held, so a backlog of waiting work slows every tick.
//!
//! A mission's tasks are those it was made with, so where a task's mission is can
//! be noted as the mission comes in, and stays right while the missions keep
//! their places. Missions come in by [`MissionBook::push`] and
//! [`MissionBook::extend`] and leave only by the book being made again from those
//! kept, which notes every place afresh. A mission is changed in place, never
//! swapped for another: a noted place that does not hold its task after all is
//! answered by reading every mission, but a task noted nowhere is taken to be in
//! none.

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

use crate::ids::TaskId;
use crate::mission::Mission;
use crate::task::Task;

/// The missions, and where each task's mission is among them.
///
/// One pointer wide: the fleet core holds it inline, and the core rides in the
/// fleet loop's future, which stays small.
#[derive(Debug, Default)]
pub struct MissionBook {
    held: Box<Held>,
}

/// What a [`MissionBook`] holds, together on the heap.
#[derive(Debug, Default)]
struct Held {
    missions: Vec<Mission>,
    /// Each task's mission by its place in `missions`: the first, where two
    /// missions hold a task of one id, as reading them in order finds it.
    place_of: HashMap<TaskId, usize>,
}

impl MissionBook {
    /// Adds `mission` after those held.
    pub fn push(&mut self, mission: Mission) {
        let place = self.held.missions.len();
        for task in mission.dag().tasks() {
            self.held.place_of.entry(task.id()).or_insert(place);
        }
        self.held.missions.push(mission);
    }

    /// Adds `missions` after those held, in their order.
    pub fn extend(&mut self, missions: impl IntoIterator<Item = Mission>) {
        for mission in missions {
            self.push(mission);
        }
    }

    /// The missions, in their order.
    #[must_use]
    pub fn into_vec(self) -> Vec<Mission> {
        self.held.missions
    }

    /// The mission `task` is of: the first that holds it.
    #[must_use]
    pub fn of_task(&self, task: TaskId) -> Option<&Mission> {
        self.held.missions.get(self.place(task)?)
    }

    /// `task`, in the first mission that holds it, to change its state.
    #[must_use]
    pub fn task_mut(&mut self, task: TaskId) -> Option<&mut Task> {
        let place = self.place(task)?;
        self.held.missions.get_mut(place)?.dag_mut().task_mut(task)
    }

    /// Where the first mission that holds `task` is.
    fn place(&self, task: TaskId) -> Option<usize> {
        let holds = |mission: &Mission| mission.dag().task(task).is_some();
        let noted = *self.held.place_of.get(&task)?;
        if self.held.missions.get(noted).is_some_and(holds) {
            Some(noted)
        } else {
            self.held.missions.iter().position(holds)
        }
    }
}

impl From<Vec<Mission>> for MissionBook {
    fn from(missions: Vec<Mission>) -> Self {
        let mut book = Self::default();
        book.extend(missions);
        book
    }
}

impl Deref for MissionBook {
    type Target = [Mission];

    fn deref(&self) -> &[Mission] {
        &self.held.missions
    }
}

impl DerefMut for MissionBook {
    fn deref_mut(&mut self) -> &mut [Mission] {
        &mut self.held.missions
    }
}

impl<'a> IntoIterator for &'a MissionBook {
    type Item = &'a Mission;
    type IntoIter = std::slice::Iter<'a, Mission>;

    fn into_iter(self) -> Self::IntoIter {
        self.held.missions.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::MissionSpec;
    use crate::task::TaskDag;

    /// A mission of `tasks` drives, with their ids.
    fn mission(tasks: usize) -> (Mission, Vec<TaskId>) {
        let tasks: Vec<Task> = (0..tasks).map(|_| Task::new("navigate")).collect();
        let ids = tasks.iter().map(Task::id).collect();
        let dag = TaskDag::new(tasks).expect("a dag");
        (Mission::new(MissionSpec::new("m"), dag), ids)
    }

    /// What reading every mission answers: the first that holds the task.
    fn scanned(book: &MissionBook, task: TaskId) -> Option<crate::ids::MissionId> {
        book.iter()
            .find(|m| m.dag().task(task).is_some())
            .map(Mission::id)
    }

    /// Every task of every mission is found in its mission, however the missions
    /// came in, and a task of none is in none.
    #[test]
    fn a_task_is_found_in_its_mission() {
        let (first, first_tasks) = mission(2);
        let (second, second_tasks) = mission(3);
        let (third, third_tasks) = mission(1);
        let ids = [first.id(), second.id(), third.id()];
        let mut book = MissionBook::default();
        book.push(first);
        book.extend([second, third]);
        assert_eq!(book.len(), 3);
        for (tasks, id) in [first_tasks, second_tasks, third_tasks].iter().zip(ids) {
            for task in tasks {
                assert_eq!(book.of_task(*task).map(Mission::id), Some(id));
                assert_eq!(book.task_mut(*task).map(|t| t.id()), Some(*task));
            }
        }
        let stranger = TaskId::new();
        assert!(book.of_task(stranger).is_none());
        assert!(book.task_mut(stranger).is_none());
    }

    /// Made again from the missions kept, the book finds their tasks where they
    /// are now and no longer finds those of the missions that left.
    #[test]
    fn a_book_made_again_finds_the_tasks_of_the_missions_kept() {
        let (gone, gone_tasks) = mission(2);
        let (kept, kept_tasks) = mission(2);
        let kept_id = kept.id();
        let mut book = MissionBook::from(vec![gone, kept]);
        let gone_id = book[0].id();
        let left: Vec<Mission> = std::mem::take(&mut book)
            .into_vec()
            .into_iter()
            .filter(|m| m.id() != gone_id)
            .collect();
        book = left.into();
        assert_eq!(book.len(), 1);
        for task in kept_tasks {
            assert_eq!(book.of_task(task).map(Mission::id), Some(kept_id));
        }
        for task in gone_tasks {
            assert!(book.of_task(task).is_none());
            assert!(book.task_mut(task).is_none());
        }
    }

    /// Where two missions hold a task of one id, the first is its mission, as
    /// reading them in order finds it.
    #[test]
    fn a_task_two_missions_hold_is_of_the_first() {
        let shared = TaskId::new();
        let with_shared = || {
            let dag = TaskDag::new(vec![Task::new("navigate").with_id(shared)]).expect("a dag");
            Mission::new(MissionSpec::new("m"), dag)
        };
        let (other, _) = mission(1);
        let book = MissionBook::from(vec![other, with_shared(), with_shared()]);
        assert_eq!(book.of_task(shared).map(Mission::id), Some(book[1].id()));
        assert_eq!(
            book.of_task(shared).map(Mission::id),
            scanned(&book, shared)
        );
    }

    /// A noted place that no longer holds its task is not trusted: missions that
    /// changed places are still answered as reading every mission answers.
    #[test]
    fn missions_that_changed_places_are_still_found() {
        let (first, first_tasks) = mission(1);
        let (second, second_tasks) = mission(1);
        let mut book = MissionBook::from(vec![first, second]);
        book.swap(0, 1);
        for task in first_tasks.into_iter().chain(second_tasks) {
            assert_eq!(book.of_task(task).map(Mission::id), scanned(&book, task));
            assert!(book.of_task(task).is_some());
            assert_eq!(book.task_mut(task).map(|t| t.id()), Some(task));
        }
    }
}
