//! Which animation belongs to what a hero does. The game's code never names
//! an animation: it says what the hero does (`flame_dash_casting`), and the
//! animation graphs of the hero (`.vnmgraph_c`) say what is played for that.
//! A graph is a tree of nodes; where one of several parts of it is played, a
//! condition stands at each. From those conditions follows what must be going
//! on while an animation is played.

use crate::kv3::{self, Node};
use crate::preview::{compiled, Sources};
use crate::resource::Resource;
use std::collections::{BTreeSet, HashMap};

/// Graphs in graphs, and nodes below nodes, are followed this deep.
const DEEPEST: usize = 64;
/// More graphs than this belong to no hero.
const MOST: usize = 200;

/// Something a graph asks about the hero, and an answer to it: `hero_action`,
/// `flame_dash_casting`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Said {
    pub about: String,
    pub is: String,
}

/// Something that can be going on, for whoever wants to know.
pub(crate) trait Going: Ord + Clone {
    /// What is going on when this and the other are; none when that cannot be.
    fn with(&self, other: &Self) -> Option<Self>;
}

/// One of these is going on; `None`: it can be anything.
pub(crate) type Told<G> = Option<BTreeSet<G>>;

/// One or the other is the case.
pub(crate) fn either<G: Going>(a: Told<G>, b: Told<G>) -> Told<G> {
    Some(a?.into_iter().chain(b?).collect())
}

/// Both are the case. If they do not go together, the second one counts.
fn both<G: Going>(a: Told<G>, b: Told<G>) -> Told<G> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let together: BTreeSet<G> = a.iter().flat_map(|a| b.iter().filter_map(|b| a.with(b))).collect();
            Some(if together.is_empty() { b } else { together })
        }
        (a, b) => b.or(a),
    }
}

/// The graphs of a model and those in them, by their files.
struct Graphs(HashMap<String, Node>);

impl Graphs {
    fn read(sources: &Sources, first: &[String]) -> Graphs {
        let mut all: HashMap<String, Node> = HashMap::new();
        let mut asked: BTreeSet<String> = first.iter().cloned().collect();
        let mut next = asked.clone();
        while !next.is_empty() && all.len() < MOST {
            for (path, (_, bytes)) in sources.get(&std::mem::take(&mut next)) {
                match Resource::parse(&bytes).and_then(|r| kv3::read(&r.block("DATA").ok_or("it has no DATA block")?.data)) {
                    Ok(graph) => {
                        let inner = graph.at("m_resources").list().iter().map(Node::text).filter(|r| r.contains(".vnmgraph")).map(compiled);
                        next.extend(inner.filter(|path| asked.insert(path.clone())));
                        all.insert(path, graph);
                    }
                    Err(e) => log::debug!("actions: {path} could not be read: {e}"),
                }
            }
        }
        Graphs(all)
    }
}

/// A number of another node or of a place in a list; none is written as -1.
fn number(node: &Node, name: &str) -> Option<usize> {
    node.at(name).whole().and_then(|n| usize::try_from(n).ok())
}

fn numbers<'a>(node: &'a Node, name: &str) -> impl Iterator<Item = usize> + 'a {
    node.at(name).list().iter().filter_map(|n| n.whole().and_then(|n| usize::try_from(n).ok()))
}

/// `CNmStateNode` of `CNmStateNode::CDefinition`.
fn kind(node: &Node) -> &str {
    node.at("_class").text().split("::").next().unwrap_or_default()
}

/// An animation in a graph.
pub(crate) struct Played<'a> {
    pub clip: &'a str,
    /// It starts over when it is through.
    pub again: bool,
}

type Means<'f, G> = &'f dyn Fn(&Said) -> BTreeSet<G>;

struct Walk<'a, 'f, G: Going> {
    graphs: &'a Graphs,
    /// What an answer means; nothing when it is about something else.
    means: Means<'f, G>,
    found: &'f mut dyn FnMut(Played<'_>, &Told<G>),
}

#[derive(Clone, Copy)]
struct Graph<'a> {
    nodes: &'a [Node],
    root: &'a Node,
}

impl<'a> Graph<'a> {
    fn of(root: &'a Node) -> Graph<'a> {
        Graph { nodes: root.at("m_nodes").list(), root }
    }

    /// The question with a number: `hero_action`.
    fn question(&self, node: &Node, name: &str) -> &'a str {
        number(node, name).and_then(|at| self.root.at("m_controlParameterIDs").list().get(at)).map(Node::text).unwrap_or_default()
    }
}

/// The questions about what the hero does. Others are about where it is, or how it moves.
const DOING: [&str; 6] = ["hero_action", "hero_action_source", "hero_state", "base_action", "base_state", "shoot"];

/// What is known when a condition holds.
struct Held<G: Going> {
    told: Told<G>,
    /// It holds because something is over, or because the hero does something else.
    over: bool,
}

impl<'a, G: Going> Walk<'a, '_, G> {
    /// What one of these answers to a question tells.
    fn answered(&self, about: &str, answers: &[Node]) -> Told<G> {
        let each = answers.iter().map(|id| (self.means)(&Said { about: about.to_string(), is: id.text().to_lowercase() })).map(|m| (!m.is_empty()).then_some(m));
        each.reduce(either).flatten()
    }

    /// What is known when a condition holds, or with `not` when it does not.
    fn held(&self, graph: Graph<'a>, condition: Option<usize>, not: bool, deep: usize) -> Held<G> {
        let nothing = Held { told: None, over: false };
        let Some(node) = condition.and_then(|at| graph.nodes.get(at)).filter(|_| deep < DEEPEST) else { return nothing };
        match kind(node) {
            "CNmIDComparisonNode" => {
                let question = graph.question(node, "m_nInputValueNodeIdx");
                let told = self.answered(question, node.at("m_comparisionIDs").list());
                if (node.at("m_comparison").text() == "Matches") != not {
                    Held { over: told.is_none() && DOING.contains(&question), told }
                } else {
                    Held { told: None, over: told.is_some() }
                }
            }
            "CNmNotNode" => self.held(graph, number(node, "m_nInputValueNodeIdx"), !not, deep + 1),
            all @ ("CNmAndNode" | "CNmOrNode") => {
                let parts = numbers(node, "m_conditionNodeIndices").map(|at| self.held(graph, Some(at), not, deep + 1));
                // Not all of them is one of them not.
                let together = (all == "CNmAndNode") != not;
                let join = |a: Held<G>, b: Held<G>| Held { told: if together { both(a.told, b.told) } else { either(a.told, b.told) }, over: a.over || b.over };
                parts.reduce(join).unwrap_or(nothing)
            }
            _ => nothing,
        }
    }

    /// What is known while each state of a machine is played.
    fn states(&self, graph: Graph<'a>, machine: &Node) -> Vec<Told<G>> {
        let states = machine.at("m_stateDefinitions").list();
        // How a state is reached: from which one, and what is known then.
        let mut ways: Vec<Vec<(Option<usize>, Held<G>)>> = states.iter().map(|_| Vec::new()).collect();
        for (from, state) in states.iter().enumerate() {
            // Where the machine can start. Many of these conditions only say what must not be, which tells nothing.
            let entry = self.held(graph, number(state, "m_nEntryConditionNodeIdx"), false, 0);
            if entry.told.is_some() || number(machine, "m_nDefaultStateIndex") == Some(from) {
                ways[from].push((None, entry));
            }
            for change in state.at("m_transitionDefinitions").list() {
                if let Some(to) = number(change, "m_nTargetStateIdx").and_then(|to| ways.get_mut(to)) {
                    to.push((Some(from), self.held(graph, number(change, "m_nConditionNodeIdx"), false, 0)));
                }
            }
        }
        // `None`: no way to it is known yet.
        let mut known: Vec<Option<Told<G>>> = vec![None; states.len()];
        for _ in 0..=states.len().min(16) {
            for at in 0..states.len() {
                let told = ways[at].iter().filter_map(|(from, held)| match (from, &held.told) {
                    // What follows by itself belongs to what it follows.
                    (Some(from), None) if !held.over => known[*from].clone(),
                    (_, told) => Some(told.clone()),
                });
                if let Some(told) = told.reduce(either) {
                    known[at] = Some(told);
                }
            }
        }
        known.into_iter().map(Option::flatten).collect()
    }

    /// Goes through a node and those below it. `told`: what is known on the way to it.
    fn node(&mut self, graph: Graph<'a>, at: Option<usize>, told: &Told<G>, deep: usize) {
        let Some(node) = at.and_then(|at| graph.nodes.get(at)).filter(|_| deep < DEEPEST) else { return };
        let deep = deep + 1;
        let resource = |place: Option<usize>| place.and_then(|at| graph.root.at("m_resources").list().get(at)).map(Node::text).filter(|r| !r.is_empty());
        match kind(node) {
            "CNmStateMachineNode" => {
                let known = self.states(graph, node);
                for (state, more) in node.at("m_stateDefinitions").list().iter().zip(known) {
                    self.node(graph, number(state, "m_nStateNodeIdx"), &both(told.clone(), more), deep);
                }
            }
            "CNmClipNode" | "CNmTimeControlledClipNode" | "CNmAnimationPoseNode" => {
                if let Some(clip) = resource(number(node, "m_nDataSlotIdx")) {
                    (self.found)(Played { clip: &compiled(clip), again: node.at("m_bAllowLooping").whole() == Some(1) }, told);
                }
            }
            "CNmReferencedGraphNode" => {
                let slot = number(node, "m_nReferencedGraphIdx").and_then(|at| graph.root.at("m_referencedGraphSlots").list().get(at));
                let graphs = self.graphs;
                match slot.and_then(|slot| resource(number(slot, "m_dataSlotIdx"))).and_then(|path| graphs.0.get(&compiled(path))) {
                    Some(inner) => self.node(Graph::of(inner), number(inner, "m_nRootNodeIdx"), told, deep),
                    None => self.node(graph, number(node, "m_nFallbackNodeIdx"), told, deep),
                }
            }
            "CNmIDBasedClipSelectorNode" => {
                let about = graph.question(node, "m_nParameterNodeIdx");
                for (id, at) in node.at("m_optionIDs").list().iter().zip(numbers(node, "m_optionNodeIndices")) {
                    let more = self.answered(about, std::slice::from_ref(id));
                    self.node(graph, Some(at), &both(told.clone(), more), deep);
                }
                self.node(graph, number(node, "m_nFallbackNodeIdx"), told, deep);
            }
            "CNmSelectorNode" | "CNmClipSelectorNode" => {
                let conditions: Vec<usize> = numbers(node, "m_conditionNodeIndices").collect();
                for (i, at) in numbers(node, "m_optionNodeIndices").enumerate() {
                    let more = self.held(graph, conditions.get(i).copied(), false, 0).told;
                    self.node(graph, Some(at), &both(told.clone(), more), deep);
                }
            }
            _ => {
                let one = ["m_nChildNodeIdx", "m_nBaseNodeIdx"].into_iter().filter_map(|name| number(node, name));
                let layers = node.at("m_layerDefinition").list().iter().filter_map(|layer| number(layer, "m_nInputNodeIdx"));
                let many = ["m_sourceNodeIndices", "m_optionNodeIndices"].into_iter().flat_map(|name| numbers(node, name));
                for at in one.chain(layers).chain(many) {
                    self.node(graph, Some(at), told, deep);
                }
            }
        }
    }
}

/// Goes through every animation the graphs of a model play, with what must be
/// going on then. `model`: its block of values. `means`: what an answer to a
/// question means, nothing when it is about something else.
pub(crate) fn clips<G: Going>(sources: &Sources, model: &Node, means: Means<'_, G>, found: &mut dyn FnMut(Played<'_>, &Told<G>)) {
    let begun = std::time::Instant::now();
    let first: Vec<String> = model.at("m_animGraph2Refs").list().iter().map(|g| g.at("m_hGraph").text()).filter(|g| !g.is_empty()).map(compiled).collect();
    let graphs = Graphs::read(sources, &first);
    for path in &first {
        if let Some(root) = graphs.0.get(path) {
            Walk { graphs: &graphs, means, found: &mut *found }.node(Graph::of(root), number(root, "m_nRootNodeIdx"), &None, 0);
        }
    }
    log::debug!("actions: {} animation graph(s) looked through in {} ms", graphs.0.len(), begun.elapsed().as_millis());
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::kv3::testing::{encode, T};
    use crate::preview::testing::file;
    use crate::resource::ResourceBlock;

    /// A node of a graph.
    pub fn node(kind: &'static str, mut settings: Vec<(&'static str, T<'static>)>) -> T<'static> {
        settings.insert(0, ("_class", T::S(Box::leak(format!("{kind}::CDefinition").into_boxed_str()))));
        T::Obj(settings)
    }

    pub fn list(numbers: &[i32]) -> T<'static> {
        T::List(numbers.iter().map(|n| T::I(*n)).collect())
    }

    pub fn words(all: &[&'static str]) -> T<'static> {
        T::List(all.iter().map(|w| T::S(w)).collect())
    }

    /// Asks for one of several answers of the question with this number.
    pub fn asks(about: i32, how: &'static str, ids: &[&'static str]) -> T<'static> {
        node("CNmIDComparisonNode", vec![("m_nInputValueNodeIdx", T::I(about)), ("m_comparison", T::S(how)), ("m_comparisionIDs", words(ids))])
    }

    /// A state with where it goes: (state, condition).
    pub fn state(at: i32, entry: i32, to: &[(i32, i32)]) -> T<'static> {
        let changes = to.iter().map(|(to, condition)| T::Obj(vec![("m_nTargetStateIdx", T::I(*to)), ("m_nConditionNodeIdx", T::I(*condition))])).collect();
        T::Obj(vec![("m_nStateNodeIdx", T::I(at)), ("m_nEntryConditionNodeIdx", T::I(entry)), ("m_transitionDefinitions", T::List(changes))])
    }

    /// A graph file: what it can ask about, what it plays, and its nodes.
    pub fn graph(asks: &[&'static str], plays: &[&'static str], root: i32, nodes: Vec<T<'static>>) -> Vec<u8> {
        let data = T::Obj(vec![
            ("m_controlParameterIDs", words(asks)),
            ("m_referencedGraphSlots", T::List((0..plays.len() as i32).map(|i| T::Obj(vec![("m_dataSlotIdx", T::I(i))])).collect())),
            ("m_resources", words(plays)),
            ("m_nRootNodeIdx", T::I(root)),
            ("m_nodes", T::List(nodes)),
        ]);
        file(&[], vec![ResourceBlock { kind: *b"DATA", data: encode(&data) }])
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::preview::Archive;
    use crate::testutil::build_vpk;

    /// The answer itself, if it is one of these.
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    struct Is(String);
    impl Going for Is {
        fn with(&self, other: &Is) -> Option<Is> {
            (self == other).then(|| self.clone())
        }
    }

    #[test]
    fn a_graph_says_what_goes_on_in_each_animation() {
        let clip = |slot: i32, again: i32| node("CNmClipNode", vec![("m_nDataSlotIdx", T::I(slot)), ("m_bAllowLooping", T::I(again))]);
        let child = |at: i32| node("CNmStateNode", vec![("m_nChildNodeIdx", T::I(at))]);
        // Standing; on "dash_casting" the start of the dash, and after that, without a word, its
        // middle. From there it goes back when the dash is over, or by itself to what comes after.
        let dash = graph(
            &["hero_action"],
            &["c/idle.vnmclip", "c/dash_start.vnmclip", "c/dash_loop.vnmclip", "c/after.vnmclip"],
            0,
            vec![
                node("CNmStateMachineNode", vec![("m_nDefaultStateIndex", T::I(0)), ("m_stateDefinitions", T::List(vec![state(1, -1, &[(1, 7), (3, 12)]), state(3, -1, &[(2, 8)]), state(5, -1, &[(0, 9), (3, 9)]), state(10, -1, &[(0, 8)])]))]),
                child(2),
                clip(0, 1),
                child(4),
                clip(1, 0),
                child(6),
                clip(2, 1),
                asks(0, "Matches", &["Dash_Casting"]),
                node("CNmStateCompletedConditionNode", vec![]),
                asks(0, "DoesntMatch", &["dash_casting"]),
                child(11),
                clip(3, 0),
                // Asked for together with something nobody knows, so it can be anything.
                asks(0, "Matches", &["dash_casting", "emote"]),
            ],
        );
        // The hero's own graph plays the other one unless the hero is asleep.
        let hero = graph(
            &["base_state"],
            &["g/dash.vnmgraph", "c/sleep.vnmclip", "g/lost.vnmgraph"],
            0,
            vec![
                node("CNmLayerBlendNode", vec![("m_nBaseNodeIdx", T::I(1)), ("m_layerDefinition", T::List(vec![T::Obj(vec![("m_nInputNodeIdx", T::I(5))])]))]),
                node("CNmSelectorNode", vec![("m_optionNodeIndices", list(&[2, 3])), ("m_conditionNodeIndices", list(&[4, 6]))]),
                clip(1, 1),
                node("CNmReferencedGraphNode", vec![("m_nReferencedGraphIdx", T::I(0)), ("m_nFallbackNodeIdx", T::I(-1))]),
                asks(0, "Matches", &["asleep"]),
                // Points to itself.
                node("CNmSpeedScaleNode", vec![("m_nChildNodeIdx", T::I(5))]),
                node("CNmNotNode", vec![("m_nInputValueNodeIdx", T::I(4))]),
            ],
        );
        let dir = tempfile::tempdir().unwrap();
        let pak = dir.path().join("pak01_dir.vpk");
        std::fs::write(&pak, build_vpk(&[("g/hero.vnmgraph_c", hero.as_slice()), ("g/dash.vnmgraph_c", dash.as_slice())])).unwrap();
        let sources = Sources { archives: vec![Archive { dir: pak, chunks: Vec::new() }] };
        let model = kv3::read(&encode(&T::Obj(vec![("m_animGraph2Refs", T::List(vec![T::Obj(vec![("m_hGraph", T::S("g/hero.vnmgraph"))])]))]))).unwrap();

        let mut found: Vec<(String, String)> = Vec::new();
        let means = |said: &Said| ["dash_casting", "asleep"].contains(&said.is.as_str()).then(|| Is(format!("{} {}", said.about, said.is))).into_iter().collect();
        clips(&sources, &model, &means, &mut |played, told| {
            let told = told.as_ref().map_or("anything".to_string(), |t| t.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(", "));
            found.push((format!("{}{}", played.clip, if played.again { " again" } else { "" }), told));
        });
        let of = |clip: &str| found.iter().find(|f| f.0 == clip).map(|f| f.1.as_str()).unwrap_or_else(|| panic!("{clip}: {found:?}"));
        assert_eq!(of("c/sleep.vnmclip_c again"), "base_state asleep");
        assert_eq!(of("c/dash_start.vnmclip_c"), "hero_action dash_casting");
        assert_eq!(of("c/dash_loop.vnmclip_c again"), "hero_action dash_casting", "what follows by itself belongs to what it follows");
        assert_eq!(of("c/idle.vnmclip_c again"), "anything", "all return to it, and it belongs to none of them");
        assert_eq!(of("c/after.vnmclip_c"), "anything", "it is also played for something else");
        assert_eq!(found.len(), 5);
    }
}
