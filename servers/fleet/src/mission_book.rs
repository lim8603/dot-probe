//! The missions a fleet holds, in the order they came in, with each found by
//! its id or by a task's id without reading every mission, and each stamped
//! when it may have changed.
//!
//! The fleet asks which mission a task is of, and for the task itself, many times
//! a tick: for each waiting task, each robot's report, each task event. Read
//! mission by mission, that grows with the tasks asked for times the missions
//! held, so a backlog of waiting work slows every tick.
//!
//! Where a task's mission is is noted as the mission comes in, and stays right while
//! the missions keep their places and their tasks. A mission is given other tasks by
//! [`MissionBook::change_tasks`] alone, which notes them. Missions come in by [`MissionBook::push`] and
//! [`MissionBook::extend`] and leave by [`MissionBook::take_where`], which notes
//! the places of those left afresh, as [`MissionBook::sort_by_key`] does.
//!
//! A mission can be changed only through the book: by [`MissionBook::task_mut`],
//! [`MissionBook::of_id_mut`], [`MissionBook::change_tasks`] or its place (`book[place]`), each of which gives
//! the mission a new [revision](MissionBook::revision_of) as it hands it out (see
//! [`Stamped`]). So nothing here gives out a mission to change without a new
//! revision, the whole slice least of all.

use std::collections::HashMap;
use std::ops::{Deref, Index, IndexMut};

use crate::ids::{MissionId, TaskId};
use crate::mission::Mission;
use crate::stamped::Stamped;
use crate::task::{Task, TaskDag};

/// The missions, where each is by its id and by its tasks' ids, and each one's
/// revision.
#[derive(Debug, Default)]
pub struct MissionBook {
    missions: Stamped<Mission>,
    /// Each task's mission by its place in `missions`: the first, where two
    /// missions hold a task of one id, as reading them in order finds it.
    place_of: HashMap<TaskId, usize>,
    /// Each mission's place in `missions`: the first of an id.
    place_of_mission: HashMap<MissionId, usize>,
}

impl MissionBook {
    /// Notes where every mission and task is, afresh.
    fn note_places(&mut self) {
        self.place_of.clear();
        self.place_of_mission.clear();
        for (place, mission) in self.missions.iter().enumerate() {
            self.place_of_mission.entry(mission.id()).or_insert(place);
            for task in mission.dag().tasks() {
                self.place_of.entry(task.id()).or_insert(place);
            }
        }
    }

    /// Adds `mission` after those held.
    pub fn push(&mut self, mission: Mission) {
        let place = self.missions.len();
        self.place_of_mission.entry(mission.id()).or_insert(place);
        for task in mission.dag().tasks() {
            self.place_of.entry(task.id()).or_insert(place);
        }
        self.missions.push(mission);
    }

    /// Adds `missions` after those held, in their order.
    pub fn extend(&mut self, missions: impl IntoIterator<Item = Mission>) {
        for mission in missions {
            self.push(mission);
        }
    }

    /// Takes out the missions `gone` picks, in their order. Those left keep
    /// their order and their revisions.
    pub fn take_where(&mut self, gone: impl FnMut(&Mission) -> bool) -> Vec<Mission> {
        let taken = self.missions.take_where(gone);
        self.note_places();
        taken
    }

    /// Puts the missions in the order of `key`, those of one key as they stood. Each
    /// keeps its revision.
    pub fn sort_by_key<K: Ord>(&mut self, key: impl FnMut(&Mission) -> K) {
        self.missions.sort_by_key(key);
        self.note_places();
    }

    /// The mission of `id`: the first of that id.
    #[must_use]
    pub fn of_id(&self, id: MissionId) -> Option<&Mission> {
        self.missions.get(*self.place_of_mission.get(&id)?)
    }

    /// The mission of `id`, to change it: it is given a new revision.
    #[must_use]
    pub fn of_id_mut(&mut self, id: MissionId) -> Option<&mut Mission> {
        let place = *self.place_of_mission.get(&id)?;
        self.missions.get_mut(place)
    }

    /// Lets `change` add tasks to the mission of `id` or replace some, and notes where
    /// they are. The mission is given a new revision. Returns what `change` does, `None`
    /// where no mission has the id.
    pub(crate) fn change_tasks<T>(
        &mut self,
        id: MissionId,
        change: impl FnOnce(&mut TaskDag) -> T,
    ) -> Option<T> {
        let changed = change(self.of_id_mut(id)?.dag_mut());
        self.note_places();
        Some(changed)
    }

    /// The revision of the mission of `id`: unlike any it or another mission of
    /// the book had before, and the same until the mission is next handed out to
    /// be changed.
    #[must_use]
    pub fn revision_of(&self, id: MissionId) -> Option<u64> {
        self.missions.revision(*self.place_of_mission.get(&id)?)
    }

    /// The mission `task` is of: the first that holds it.
    #[must_use]
    pub fn of_task(&self, task: TaskId) -> Option<&Mission> {
        self.missions.get(*self.place_of.get(&task)?)
    }

    /// `task`, in the first mission that holds it, to change its state: the
    /// mission is given a new revision.
    #[must_use]
    pub fn task_mut(&mut self, task: TaskId) -> Option<&mut Task> {
        let place = *self.place_of.get(&task)?;
        self.missions.get_mut(place)?.dag_mut().task_mut(task)
    }
}

impl From<Vec<Mission>> for MissionBook {
    fn from(missions: Vec<Mission>) -> Self {
        let mut book = Self::default();
        book.extend(missions);
        book
    }
}

/// Read as a slice. There is no `DerefMut`: a mission changed through the slice
/// would keep its revision.
impl Deref for MissionBook {
    type Target = [Mission];

    fn deref(&self) -> &[Mission] {
        &self.missions
    }
}

impl Index<usize> for MissionBook {
    type Output = Mission;

    fn index(&self, place: usize) -> &Mission {
        &self.missions[place]
    }
}

/// The mission at `place`, to change it: it is given a new revision.
impl IndexMut<usize> for MissionBook {
    fn index_mut(&mut self, place: usize) -> &mut Mission {
        &mut self.missions[place]
    }
}

impl<'a> IntoIterator for &'a MissionBook {
    type Item = &'a Mission;
    type IntoIter = std::slice::Iter<'a, Mission>;

    fn into_iter(self) -> Self::IntoIter {
        self.missions.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::MissionSpec;

    /// A mission of `tasks` drives, with their ids.
    fn mission(tasks: usize) -> (Mission, Vec<TaskId>) {
        let tasks: Vec<Task> = (0..tasks).map(|_| Task::new("navigate")).collect();
        let ids = tasks.iter().map(Task::id).collect();
        let dag = TaskDag::new(tasks).expect("a dag");
        (Mission::new(MissionSpec::new("m"), dag), ids)
    }

    /// What reading every mission answers: the first that holds the task.
    fn scanned(book: &MissionBook, task: TaskId) -> Option<MissionId> {
        book.iter()
            .find(|m| m.dag().task(task).is_some())
            .map(Mission::id)
    }

    /// Every mission's revision, in the book's order.
    fn revisions(book: &MissionBook) -> Vec<u64> {
        book.iter()
            .map(|m| book.revision_of(m.id()).expect("a revision"))
            .collect()
    }

    /// Every task of every mission is found in its mission, and every mission by
    /// its id, however the missions came in; a task or a mission of none is in
    /// none.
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
            assert_eq!(book.of_id(id).map(Mission::id), Some(id));
            for task in tasks {
                assert_eq!(book.of_task(*task).map(Mission::id), Some(id));
                assert_eq!(book.task_mut(*task).map(|t| t.id()), Some(*task));
            }
        }
        let stranger = TaskId::new();
        assert!(book.of_task(stranger).is_none());
        assert!(book.task_mut(stranger).is_none());
        assert!(book.of_id(MissionId::new()).is_none());
        assert!(book.of_id_mut(MissionId::new()).is_none());
        assert!(book.revision_of(MissionId::new()).is_none());
    }

    /// With missions taken out, the book finds the tasks of those left where
    /// they are now, no longer finds those taken, and hands the taken ones back
    /// in their order.
    #[test]
    fn a_book_finds_the_tasks_of_the_missions_left() {
        let (gone, gone_tasks) = mission(2);
        let (kept, kept_tasks) = mission(2);
        let (also_gone, _) = mission(1);
        let (gone_id, kept_id, also_gone_id) = (gone.id(), kept.id(), also_gone.id());
        let mut book = MissionBook::from(vec![gone, kept, also_gone]);
        let taken = book.take_where(|m| m.id() != kept_id);
        assert_eq!(
            taken.iter().map(Mission::id).collect::<Vec<_>>(),
            [gone_id, also_gone_id]
        );
        assert_eq!(book.len(), 1);
        assert_eq!(book.of_id(kept_id).map(Mission::id), Some(kept_id));
        for task in kept_tasks {
            assert_eq!(book.of_task(task).map(Mission::id), Some(kept_id));
        }
        assert!(book.of_id(gone_id).is_none());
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

    /// Each way a mission is handed out to be changed gives that mission, and no
    /// other, a revision the book has not given before; reading gives none.
    #[test]
    fn a_mission_handed_out_to_change_has_a_new_revision() {
        let (first, first_tasks) = mission(2);
        let (second, _) = mission(1);
        let (third, _) = mission(1);
        let (second_id, third_id) = (second.id(), third.id());
        let mut book = MissionBook::from(vec![first, second, third]);
        let mut seen = revisions(&book);
        assert_eq!(seen.len(), 3);
        assert!(
            seen[0] != seen[1] && seen[1] != seen[2] && seen[0] != seen[2],
            "{seen:?}"
        );

        // Reading by any way moves nothing.
        let _ = (book.of_task(first_tasks[0]), book.of_id(second_id));
        let _ = (
            book[2].id(),
            book.iter().count(),
            (&book).into_iter().count(),
        );
        assert_eq!(revisions(&book), seen);

        let mut changed = |book: &mut MissionBook, place: usize, by: &str| {
            let now = revisions(book);
            for (other, (before, after)) in seen.iter().zip(&now).enumerate() {
                if other == place {
                    assert!(after > before, "{by}: the mission's revision moved on");
                    assert!(!seen.contains(after), "{by}: to one not given before");
                } else {
                    assert_eq!(after, before, "{by}: no other mission's moved");
                }
            }
            seen = now;
        };
        assert!(book.task_mut(first_tasks[1]).is_some());
        changed(&mut book, 0, "a task");
        assert!(book.of_id_mut(second_id).is_some());
        changed(&mut book, 1, "an id");
        let _ = &mut book[2];
        changed(&mut book, 2, "a place");

        // A mission that comes in gets a revision of its own, and those left
        // when others go keep theirs.
        let (fourth, _) = mission(1);
        book.push(fourth);
        let with_fourth = revisions(&book);
        assert_eq!(with_fourth[..3], seen[..]);
        assert!(!seen.contains(&with_fourth[3]));
        let _ = book.take_where(|m| m.id() == second_id);
        assert_eq!(
            revisions(&book),
            [with_fourth[0], with_fourth[2], with_fourth[3]]
        );
        assert_eq!(book.revision_of(third_id), Some(with_fourth[2]));
    }
}
