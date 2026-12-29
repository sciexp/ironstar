//! Decisions and views. Both are pure: they see only what they are given, and change nothing.
//!
//! They are specified in `spec/Ironstar/Decider.lean`. The names here, and the form of the helper
//! for tests, are those of [fmodel-rust](https://github.com/fraktalio/fmodel-rust).

type Decide<'a, C, S, E, Refusal> =
    Box<dyn Fn(&C, &S) -> Result<Vec<E>, Refusal> + Send + Sync + 'a>;
type Evolve<'a, S, E> = Box<dyn Fn(&S, &E) -> S + Send + Sync + 'a>;
type Initial<'a, S> = Box<dyn Fn() -> S + Send + Sync + 'a>;

/// Answers a command with new events, or refuses it with a reason.
pub struct Decider<'a, C, S, E, Refusal> {
    pub decide: Decide<'a, C, S, E, Refusal>,
    /// It cannot refuse, because an event has already happened.
    pub evolve: Evolve<'a, S, E>,
    pub initial_state: Initial<'a, S>,
}

/// What a page or a list shows, built from events.
pub struct View<'a, S, E> {
    pub evolve: Evolve<'a, S, E>,
    pub initial_state: Initial<'a, S>,
}

impl<C, S, E, Refusal> Decider<'_, C, S, E, Refusal> {
    /// # Errors
    ///
    /// When the command is refused in the state to which these events lead.
    pub fn compute_new_events(&self, events: &[E], command: &C) -> Result<Vec<E>, Refusal> {
        let state = events.iter().fold((self.initial_state)(), |state, event| {
            (self.evolve)(&state, event)
        });
        (self.decide)(command, &state)
    }
}

impl<S, E> View<'_, S, E> {
    /// Goes on from a state, or from the beginning.
    #[must_use]
    pub fn compute_new_state(&self, state: Option<S>, events: &[&E]) -> S {
        let state = state.unwrap_or_else(|| (self.initial_state)());
        events
            .iter()
            .fold(state, |state, event| (self.evolve)(&state, event))
    }
}

/// Which stream a command or an event belongs to.
pub trait Identifier {
    fn identifier(&self) -> String;
}

/// A test in three steps: what has happened, what is asked, what follows.
pub struct DeciderTestSpecification<'a, C, S, E, Refusal> {
    decider: Option<Decider<'a, C, S, E, Refusal>>,
    events: Vec<E>,
    command: Option<C>,
}

impl<C, S, E, Refusal> Default for DeciderTestSpecification<'_, C, S, E, Refusal> {
    fn default() -> Self {
        Self {
            decider: None,
            events: Vec::new(),
            command: None,
        }
    }
}

impl<'a, C, S, E, Refusal> DeciderTestSpecification<'a, C, S, E, Refusal>
where
    C: std::fmt::Debug,
    E: PartialEq + std::fmt::Debug,
    Refusal: PartialEq + std::fmt::Debug,
{
    #[must_use]
    pub fn for_decider(mut self, decider: Decider<'a, C, S, E, Refusal>) -> Self {
        self.decider = Some(decider);
        self
    }

    #[must_use]
    pub fn given(mut self, events: Vec<E>) -> Self {
        self.events = events;
        self
    }

    #[must_use]
    pub fn when(mut self, command: C) -> Self {
        self.command = Some(command);
        self
    }

    /// # Panics
    ///
    /// When other events follow, or the command is refused.
    #[track_caller]
    pub fn then(self, expected: Vec<E>) {
        self.check(Ok(expected));
    }

    /// # Panics
    ///
    /// When events follow, or the refusal is another one.
    #[track_caller]
    pub fn then_error(self, expected: Refusal) {
        self.check(Err(expected));
    }

    #[track_caller]
    #[expect(clippy::panic, reason = "only tests call it")]
    fn check(self, expected: Result<Vec<E>, Refusal>) {
        let (Some(decider), Some(command)) = (self.decider, self.command) else {
            panic!("it needs `for_decider` and `when`");
        };
        let answer = decider.compute_new_events(&self.events, &command);
        assert_eq!(answer, expected, "after {:?}, {command:?}", self.events);
    }
}
