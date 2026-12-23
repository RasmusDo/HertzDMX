//! Reads GDTF files, the format that light manufacturers and GDTF Share use (DIN SPEC 15800).

use crate::archive::Archive;
use crate::draft::{finish, keep_in_reach, middle, says, value_at, Draft, DraftAlternative, OTHER};
use hertz_model::{
    Attribute, Channel, FixtureProfile, Level, Mode, Pixel, Range, Source, UNIVERSE_SIZE,
};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

/// Geometries can refer to each other, so a damaged file could go round in circles.
const MAX_PLACES: usize = 20_000;
const MAX_DEPTH: usize = 32;
const MAX_PIXELS: usize = UNIVERSE_SIZE as usize;

pub fn read<R: Read + Seek>(reader: R) -> Result<FixtureProfile, String> {
    let mut archive = Archive::open(reader)?;
    let xml = archive
        .read("description.xml")
        .map_err(|_| "it holds no fixture description")?;
    read_description(&String::from_utf8_lossy(&xml))
}

fn read_description(xml: &str) -> Result<FixtureProfile, String> {
    let xml = xml.trim_start_matches('\u{feff}');
    let document = Document::parse(xml).map_err(|e| e.to_string())?;
    let fixture =
        child(document.root_element(), "FixtureType").ok_or("it does not describe a fixture")?;
    let text = |name| fixture.attribute(name).unwrap_or_default().trim();
    let name = [text("Name"), text("LongName"), text("ShortName")]
        .into_iter()
        .find(|name| !name.is_empty())
        .ok_or("the fixture has no name")?;
    let long = text("LongName");
    let aliases = (!long.is_empty() && long != name).then(|| long.to_owned());

    let reader = Reader::new(fixture);
    let mut modes = Vec::new();
    let mut problem = None;
    for mode in children(fixture, "DMXModes", "DMXMode") {
        // One mode that Hertz cannot use does not spoil the others.
        match reader.mode(mode) {
            Ok(mode) => modes.extend(mode),
            Err(e) => problem = problem.or(Some(e)),
        }
    }
    if modes.is_empty() {
        return Err(problem.unwrap_or("it has no mode with DMX channels".into()));
    }
    let mut profile = FixtureProfile {
        id: format!(
            "gdtf/{}",
            id(text("FixtureTypeID"), text("Manufacturer"), name)
        ),
        manufacturer: text("Manufacturer").to_owned(),
        name: name.to_owned(),
        aliases: aliases.into_iter().collect(),
        categories: categories(&modes),
        modes,
        source: Some(Source {
            library: "GDTF".into(),
            version: revision(fixture),
            url: "https://gdtf-share.com".into(),
            ..Source::default()
        }),
    };
    profile.find_zones();
    profile.find_tubes();
    Ok(profile)
}

/// Every revision of a fixture has the same ID, so a newer one replaces the older one.
fn id(given: &str, manufacturer: &str, name: &str) -> String {
    let uuid: String = given
        .chars()
        .filter(|c| c.is_ascii_hexdigit() || *c == '-')
        .collect::<String>()
        .to_lowercase();
    if uuid.chars().any(|c| !matches!(c, '0' | '-')) {
        return uuid;
    }
    // Files made by hand can lack an ID.
    crate::library::slug(&format!("{manufacturer} {name}"))
}

/// The date and comment of the newest revision, such as "2024-03-05, Fixed zoom".
fn revision(fixture: Node) -> String {
    let newest = children(fixture, "Revisions", "Revision")
        .max_by_key(|r| r.attribute("Date").unwrap_or_default().to_owned());
    let Some(newest) = newest else {
        return String::new();
    };
    let date = newest.attribute("Date").unwrap_or_default();
    let date = date.split('T').next().unwrap_or_default();
    let text = newest.attribute("Text").unwrap_or_default().trim();
    let parts: Vec<&str> = [date, text].into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(", ")
}

/// GDTF files do not say what kind of light they describe.
fn categories(modes: &[Mode]) -> Vec<String> {
    let has = |attribute| modes.iter().any(|mode| mode.has(attribute));
    let mixed = (has(Attribute::Red) && has(Attribute::Green) && has(Attribute::Blue))
        || (has(Attribute::Cyan) && has(Attribute::Magenta) && has(Attribute::Yellow));
    [
        ("Moving Head", has(Attribute::Pan) && has(Attribute::Tilt)),
        ("Color Changer", mixed),
        ("Smoke", has(Attribute::Fog)),
    ]
    .into_iter()
    .filter(|(_, applies)| *applies)
    .map(|(name, _)| name.to_owned())
    .collect()
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| c.has_tag_name(name))
}

/// The elements inside a list, such as every `Wheel` in `Wheels`.
fn children<'a, 'i: 'a>(
    node: Node<'a, 'i>,
    list: &str,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    child(node, list)
        .into_iter()
        .flat_map(move |list| list.children().filter(move |c| c.has_tag_name(name)))
}

struct Reader<'a, 'i> {
    geometries: Vec<Node<'a, 'i>>,
    wheels: BTreeMap<&'a str, Vec<Slot>>,
    /// The short names that the file gives to its attributes.
    pretty: BTreeMap<&'a str, &'a str>,
}

struct Slot {
    name: String,
    colour: Option<String>,
}

impl<'a, 'i: 'a> Reader<'a, 'i> {
    fn new(fixture: Node<'a, 'i>) -> Self {
        let filters: BTreeMap<&str, &str> = child(fixture, "PhysicalDescriptions")
            .into_iter()
            .flat_map(|physical| children(physical, "Filters", "Filter"))
            .filter_map(|f| Some((f.attribute("Name")?, f.attribute("Color")?)))
            .collect();
        let slot = |slot: Node<'a, 'i>| {
            let filter = slot.attribute("Filter").and_then(|f| filters.get(f));
            Slot {
                name: slot.attribute("Name").unwrap_or_default().to_owned(),
                colour: filter
                    .copied()
                    .or(slot.attribute("Color"))
                    .and_then(hex_colour),
            }
        };
        let wheels = children(fixture, "Wheels", "Wheel").filter_map(|wheel| {
            let slots = wheel.children().filter(|c| c.has_tag_name("Slot"));
            Some((wheel.attribute("Name")?, slots.map(slot).collect()))
        });
        let pretty = child(fixture, "AttributeDefinitions")
            .into_iter()
            .flat_map(|definitions| children(definitions, "Attributes", "Attribute"))
            .filter_map(|a| Some((a.attribute("Name")?, a.attribute("Pretty")?)));
        let geometries = child(fixture, "Geometries").into_iter();
        Self {
            geometries: geometries
                .flat_map(|list| list.children().filter(Node::is_element))
                .collect(),
            wheels: wheels.collect(),
            pretty: pretty.collect(),
        }
    }

    /// Nothing if the mode does not use DMX.
    fn mode(&self, node: Node<'a, 'i>) -> Result<Option<Mode>, String> {
        let mut name = node.attribute("Name").unwrap_or_default().trim().to_owned();
        if name.is_empty() {
            name = "Default".into();
        }
        let places = self.places(node.attribute("Geometry").unwrap_or_default());
        let described: Vec<ChannelXml> = children(node, "DMXChannels", "DMXChannel")
            .map(ChannelXml::new)
            .collect();
        let mut placed: Vec<Placed> = Vec::new();
        for (index, channel) in described.iter().enumerate() {
            let everywhere: Vec<&Place> = places
                .iter()
                .filter(|place| place.geometry == channel.geometry)
                .collect();
            if everywhere.is_empty() {
                placed.push(Placed::new(index, channel, None));
            }
            for place in everywhere {
                placed.push(Placed::new(index, channel, Some(place)));
            }
        }
        placed.retain(|p| !p.addresses.is_empty());

        // A light can have a second start address. Hertz gives it one block, so the second part
        // comes right after the first.
        let mut lengths: BTreeMap<u32, u32> = BTreeMap::new();
        for (part, address) in placed.iter().flat_map(|p| &p.addresses) {
            let length = lengths.entry(*part).or_default();
            *length = (*length).max(*address);
        }
        let mut starts = BTreeMap::new();
        let mut total = 0u32;
        for (part, length) in lengths {
            if total > 0 {
                name.push_str(&format!(" (next address at {})", total + 1));
            }
            starts.insert(part, total);
            total = total.saturating_add(length);
        }
        if total == 0 {
            return Ok(None);
        }
        if total > u32::from(UNIVERSE_SIZE) {
            return Err(format!("mode \"{name}\" needs more than one universe"));
        }
        for (part, address) in placed.iter_mut().flat_map(|p| &mut p.addresses) {
            *address = starts[part] + *address - 1;
        }

        let (pixels, pixel_of) = find_pixels(&described, &placed);
        let mut slots: Vec<Option<Draft>> = vec![None; total as usize];
        for item in &placed {
            let taken = |(_, slot): &(u32, u32)| slots[*slot as usize].is_some();
            if item.addresses.iter().all(taken) {
                continue;
            }
            let channel = &described[item.channel];
            let pixel = item.part.as_ref().and_then(|p| pixel_of.get(p)).copied();
            // The same channel on another pixel follows the same value.
            let key = match pixel {
                Some(_) => channel.attribute().to_owned(),
                None => channel.name(),
            };
            let mut coarse = self.draft(&key, item, &described, &placed);
            set_pixel(&mut coarse, pixel);
            for (byte, (_, slot)) in item.addresses.iter().enumerate() {
                let slot = &mut slots[*slot as usize];
                if slot.is_none() {
                    *slot = Some(fine(&coarse, byte.min(2) as u8));
                }
            }
        }
        let drafts = slots
            .into_iter()
            .map(|slot| slot.unwrap_or_else(|| Draft::unused(0.0)))
            .collect();
        Ok(Some(finish(name, drafts, pixels)))
    }

    /// Every place in the light where a geometry of the mode appears.
    fn places(&self, root: &str) -> Vec<Place<'a>> {
        let mut places = Vec::new();
        let top = self.geometries.iter();
        if let Some(top) = top.clone().find(|g| g.attribute("Name") == Some(root)) {
            self.visit(*top, &Place::default(), 0, &mut places);
        } else {
            for geometry in top {
                self.visit(*geometry, &Place::default(), 0, &mut places);
            }
        }
        places
    }

    fn visit(
        &self,
        node: Node<'a, 'i>,
        parent: &Place<'a>,
        depth: usize,
        all: &mut Vec<Place<'a>>,
    ) {
        if depth > MAX_DEPTH || all.len() >= MAX_PLACES {
            return;
        }
        let name = node.attribute("Name").unwrap_or_default();
        let position = node.attribute("Position").and_then(matrix);
        let mut place = Place {
            geometry: name,
            matrix: position.map_or(parent.matrix, |m| multiply(&parent.matrix, &m)),
            ..parent.clone()
        };
        all.push(place.clone());
        if node.has_tag_name("GeometryReference") {
            let target = node.attribute("Geometry").unwrap_or_default();
            let mut path = parent.reference.clone().unwrap_or_default();
            path.push(name.to_owned());
            place.reference = Some(path);
            let breaks = node.children().filter(|c| c.has_tag_name("Break"));
            let breaks = breaks.map(|b| {
                let part = b.attribute("DMXBreak").and_then(|b| b.parse().ok());
                (
                    part.unwrap_or(1),
                    address(b.attribute("DMXOffset").unwrap_or("1")).unwrap_or(1),
                )
            });
            place.breaks = breaks.collect();
            // A light inside a repeated light moves along with it.
            for (part, offset) in &mut place.breaks {
                let outer = parent.breaks.iter().find(|(p, _)| p == part);
                *offset += outer.map_or(0, |(_, offset)| offset - 1);
            }
            let target = self
                .geometries
                .iter()
                .find(|g| g.attribute("Name") == Some(target));
            if let Some(target) = target {
                self.visit(*target, &place, depth + 1, all);
            }
            return;
        }
        for inner in node.children().filter(Node::is_element) {
            // Lists of cables and the like have no name.
            if inner.has_attribute("Name") {
                self.visit(inner, &place, depth + 1, all);
            }
        }
    }

    /// The channel with everything its slot can do, depending on the channels it follows.
    fn draft(
        &self,
        key: &str,
        item: &Placed,
        described: &[ChannelXml<'a, 'i>],
        placed: &[Placed],
    ) -> Draft {
        let channel = &described[item.channel];
        let windows: Vec<Option<Window>> = channel
            .functions
            .iter()
            .map(|function| find_window(function, described))
            .collect();
        // Functions can follow channels without an address. Those stay at their default.
        let slot_of = |master: usize| {
            let same = |p: &&Placed| p.channel == master;
            let here = placed.iter().filter(same).find(|p| p.part == item.part);
            let found = here.or_else(|| placed.iter().find(same))?;
            Some(found.addresses[0].1 as usize)
        };
        let leader = windows
            .iter()
            .flatten()
            .map(|window| window.master)
            .find(|master| slot_of(*master).is_some_and(|s| s != item.addresses[0].1 as usize));
        let resting = |master: usize| described[master].resting().unwrap_or(0);
        let active = |byte: u8| -> Vec<usize> {
            (0..channel.functions.len())
                .filter(|i| match &windows[*i] {
                    None => true,
                    Some(w) if Some(w.master) == leader => (w.from..=w.to).contains(&byte),
                    Some(w) => (w.from..=w.to).contains(&resting(w.master)),
                })
                .collect()
        };
        let rest = leader.map_or(0, resting);
        let mut usual = active(rest);
        if usual.is_empty() && leader.is_none() {
            usual = (0..channel.functions.len()).collect();
        }
        let mut draft = self.channel(key, channel, &usual);
        let Some((leader, slot)) = leader.and_then(|l| Some((l, slot_of(l)?))) else {
            return draft;
        };
        let edges: BTreeSet<u8> = windows
            .iter()
            .flatten()
            .filter(|w| w.master == leader)
            .flat_map(|w| [Some(w.from), w.to.checked_add(1)])
            .flatten()
            .chain([0])
            .collect();
        let edges: Vec<u8> = edges.into_iter().collect();
        for (i, from) in edges.iter().enumerate() {
            let functions = active(*from);
            let to = edges.get(i + 1).map_or(255, |next| next - 1);
            // A slot without a function there can keep its value.
            if functions != usual && !functions.is_empty() {
                draft.alternatives.push(DraftAlternative {
                    slot: slot as u16,
                    from: *from,
                    to,
                    draft: self.channel(key, channel, &functions),
                });
            }
        }
        draft
    }

    fn channel(&self, key: &str, channel: &ChannelXml<'a, 'i>, active: &[usize]) -> Draft {
        let parts = self.parts(channel, active);
        let attribute = main_attribute(&parts);
        let first = parts.iter().find(|p| p.attribute == attribute);
        let key = format!("{key}/{attribute:?}");
        let mut result = Channel::new(attribute);
        let resting = channel.resting_position(active);
        if attribute == Attribute::Unused {
            result.default = resting.unwrap_or(0.0);
            return Draft::new(key, result);
        }
        if let Some(part) = first {
            result.label = self.label(attribute, part.gdtf);
            result.degrees = degrees(attribute, &parts);
        }
        result.ranges = ranges(attribute, &parts);
        result.default = match resting.and_then(|raw| value_at(&result, raw)) {
            // Many files leave these at 0, which is the end of the movement or a closed iris.
            None | Some(0.0)
                if matches!(
                    attribute,
                    Attribute::Pan | Attribute::Tilt | Attribute::Iris
                ) =>
            {
                if attribute == Attribute::Iris {
                    1.0
                } else {
                    0.5
                }
            }
            Some(value) => value,
            None => result.default,
        };
        result.highlight = match attribute {
            Attribute::ColourWheel
            | Attribute::ColourWheel2
            | Attribute::Gobo
            | Attribute::Gobo2 => {
                let open = result.ranges.iter().find(|r| sounds_open(&r.label));
                open.map(|r| middle(r.from, r.to))
            }
            Attribute::Zoom | Attribute::Focus | Attribute::Iris | Attribute::Prism => channel
                .node
                .attribute("Highlight")
                .and_then(position)
                .and_then(|raw| value_at(&result, raw)),
            _ => None,
        };
        // One range without a level says nothing that the attribute does not say.
        if let [range] = &result.ranges[..] {
            if range.level.is_none() {
                result.ranges.clear();
            }
        }
        Draft::new(key, result)
    }

    /// Cuts the channel into parts that each do one thing.
    fn parts(&self, channel: &ChannelXml<'a, 'i>, active: &[usize]) -> Vec<Part<'a>> {
        let mut functions: Vec<&Function> = active.iter().map(|i| &channel.functions[*i]).collect();
        functions.sort_by_key(|f| f.start);
        // Two functions at the same place, without a channel that chooses between them.
        functions.dedup_by_key(|f| f.start);
        let mut parts: Vec<Part> = Vec::new();
        for (i, function) in functions.iter().enumerate() {
            let end = functions.get(i + 1).map(|next| next.start);
            let Some((from, to)) = bytes(function.start, end) else {
                continue;
            };
            let node = function.node;
            let physical = |node: Node, [from, to]: [f32; 2]| {
                let read = |name| node.attribute(name)?.trim().parse::<f32>().ok();
                let read = |name| read(name).filter(|v: &f32| v.is_finite());
                [
                    read("PhysicalFrom").unwrap_or(from),
                    read("PhysicalTo").unwrap_or(to),
                ]
            };
            let whole = Part {
                gdtf: function.attribute,
                attribute: attribute(function.attribute),
                from,
                to,
                label: node.attribute("Name").unwrap_or_default().trim().to_owned(),
                physical: physical(node, [0.0, 1.0]),
                colour: None,
                first_of_function: true,
            };
            let slots = node.attribute("Wheel").and_then(|w| self.wheels.get(w));
            let mut sets: Vec<(u32, Node)> = node
                .children()
                .filter(|c| c.has_tag_name("ChannelSet"))
                .map(|set| {
                    let start = set.attribute("DMXFrom").and_then(scaled);
                    (start.unwrap_or(function.start).max(function.start), set)
                })
                .filter(|(start, _)| end.is_none_or(|end| *start < end))
                .collect();
            sets.sort_by_key(|(start, _)| *start);
            if sets
                .first()
                .is_none_or(|(start, _)| *start > function.start)
            {
                parts.push(Part {
                    to: sets
                        .first()
                        .and_then(|(next, _)| bytes(function.start, Some(*next)))
                        .map_or(to, |(_, to)| to),
                    ..whole.clone()
                });
            }
            for (n, (start, set)) in sets.iter().enumerate() {
                let next = sets.get(n + 1).map(|(next, _)| *next).or(end);
                let Some((from, to)) = bytes(*start, next) else {
                    continue;
                };
                let slot = set
                    .attribute("WheelSlotIndex")
                    .and_then(|index| index.trim().parse::<usize>().ok())
                    .and_then(|index| slots?.get(index.checked_sub(1)?));
                let name = set.attribute("Name").unwrap_or_default().trim();
                let slot_name = slot.map_or("", |slot| slot.name.as_str());
                let label = if name.is_empty() { slot_name } else { name };
                parts.push(Part {
                    from,
                    to,
                    label: if label.is_empty() && sets.len() == 1 {
                        whole.label.clone()
                    } else {
                        label.to_owned()
                    },
                    physical: physical(*set, whole.physical),
                    colour: slot
                        .filter(|_| function.attribute.starts_with("Color"))
                        .and_then(|slot| slot.colour.clone()),
                    first_of_function: n == 0,
                    ..whole.clone()
                });
            }
        }
        parts
    }

    /// The name of a channel, when the attribute does not say it.
    fn label(&self, attribute: Attribute, gdtf: &str) -> String {
        let known = attribute != OTHER || is_standard(gdtf);
        let words = match self.pretty.get(gdtf) {
            Some(pretty) if !known => (*pretty).to_owned(),
            _ => words(gdtf),
        };
        let number = gdtf.chars().find(char::is_ascii_digit);
        let plain = matches!(
            attribute,
            Attribute::Effect | Attribute::EffectSpeed | Attribute::Control | OTHER
        );
        if (plain || number.is_some_and(|n| n > '1')) && !says(attribute, &words) {
            words
        } else {
            String::new()
        }
    }
}

/// A geometry at one place in the light. Repeated geometries have several places.
#[derive(Clone)]
struct Place<'a> {
    geometry: &'a str,
    matrix: [[f32; 4]; 4],
    /// Names of the references that lead here, if the geometry is repeated.
    reference: Option<Vec<String>>,
    breaks: Vec<(u32, u32)>,
}

impl Default for Place<'_> {
    fn default() -> Self {
        Self {
            geometry: "",
            matrix: std::array::from_fn(|row| std::array::from_fn(|c| f32::from(row == c))),
            reference: None,
            breaks: Vec::new(),
        }
    }
}

struct ChannelXml<'a, 'i> {
    node: Node<'a, 'i>,
    geometry: &'a str,
    functions: Vec<Function<'a, 'i>>,
}

struct Function<'a, 'i> {
    node: Node<'a, 'i>,
    logical: Node<'a, 'i>,
    attribute: &'a str,
    /// First DMX value, scaled to four bytes.
    start: u32,
}

/// A channel at one place, with the start address part and address of each byte.
struct Placed {
    channel: usize,
    part: Option<Vec<String>>,
    at: [f32; 3],
    addresses: Vec<(u32, u32)>,
}

/// The values of another channel for which a function applies.
struct Window {
    master: usize,
    from: u8,
    to: u8,
}

/// Part of a channel that does one thing.
#[derive(Clone)]
struct Part<'a> {
    gdtf: &'a str,
    attribute: Attribute,
    from: u8,
    to: u8,
    label: String,
    physical: [f32; 2],
    colour: Option<String>,
    first_of_function: bool,
}

impl<'a, 'i: 'a> ChannelXml<'a, 'i> {
    fn new(node: Node<'a, 'i>) -> Self {
        let logical = node.children().filter(|c| c.has_tag_name("LogicalChannel"));
        let functions = logical.flat_map(|logical| {
            let functions = logical.children();
            functions
                .filter(|c| c.has_tag_name("ChannelFunction"))
                .map(move |node| Function {
                    node,
                    logical,
                    attribute: node
                        .attribute("Attribute")
                        .or(logical.attribute("Attribute"))
                        .unwrap_or("NoFeature"),
                    start: node.attribute("DMXFrom").and_then(scaled).unwrap_or(0),
                })
        });
        Self {
            node,
            geometry: node.attribute("Geometry").unwrap_or_default(),
            functions: functions.collect(),
        }
    }

    fn attribute(&self) -> &'a str {
        let logical = child(self.node, "LogicalChannel");
        logical
            .and_then(|l| l.attribute("Attribute"))
            .unwrap_or_default()
    }

    /// The name that other parts of the file use for this channel.
    fn name(&self) -> String {
        format!("{}_{}", self.geometry, self.attribute())
    }

    /// Finds a function by a link such as "Head_Dimmer.Dimmer.Dimmer 1".
    fn function(&self, link: &str) -> Option<usize> {
        let mut parts = link.splitn(3, '.');
        if parts.next()? != self.name() {
            return None;
        }
        let (logical, name) = (parts.next()?, parts.next()?);
        let inside = |f: &&Function| f.logical.attribute("Attribute") == Some(logical);
        let named = |f: &Function| f.node.attribute("Name") == Some(name);
        if let Some(index) = self.functions.iter().position(|f| inside(&f) && named(f)) {
            return Some(index);
        }
        // Without a name of its own, a function is called after its attribute and number.
        let number: usize = name.rsplit(' ').next()?.parse().ok()?;
        let of_logical = self.functions.iter().enumerate();
        of_logical
            .filter(|(_, f)| inside(f))
            .nth(number.checked_sub(1)?)
            .map(|(index, _)| index)
    }

    /// Where the channel rests, as a position from 0.0 to 1.0.
    fn resting_position(&self, active: &[usize]) -> Option<f32> {
        let initial = self.node.attribute("InitialFunction");
        let initial = initial.and_then(|link| self.function(link));
        let function = initial
            .filter(|i| active.contains(i))
            .or(active.first().copied());
        // Old files have one default for the whole channel.
        self.node
            .attribute("Default")
            .and_then(position)
            .or_else(|| {
                self.functions
                    .get(function?)?
                    .node
                    .attribute("Default")
                    .and_then(position)
            })
    }

    fn resting(&self) -> Option<u8> {
        let all: Vec<usize> = (0..self.functions.len()).collect();
        Some((self.resting_position(&all)? * 255.0) as u8)
    }

    /// The bytes that a function covers.
    fn function_bytes(&self, index: usize) -> Option<(u8, u8)> {
        let start = self.functions[index].start;
        let next = self.functions.iter().map(|f| f.start);
        bytes(start, next.filter(|s| *s > start).min())
    }

    /// Offsets of the channel's bytes, the highest byte first. Empty for virtual channels.
    fn offsets(&self) -> Vec<u32> {
        let offsets: Vec<&str> = match self.node.attribute("Offset") {
            Some(list) => list.split(',').collect(),
            None => ["Coarse", "Fine", "Ultra", "Uber"]
                .into_iter()
                .filter_map(|name| self.node.attribute(name))
                .collect(),
        };
        offsets.into_iter().filter_map(address).collect()
    }
}

impl Placed {
    fn new(index: usize, channel: &ChannelXml, place: Option<&Place>) -> Self {
        let given = channel.node.attribute("DMXBreak").unwrap_or("1");
        let breaks = place.map_or(&[][..], |place| &place.breaks);
        let (part, start) = if given == "Overwrite" {
            breaks.last().copied().unwrap_or((1, 1))
        } else {
            let part = given.parse().unwrap_or(1);
            let start = breaks.iter().find(|(p, _)| *p == part);
            (part, start.map_or(1, |(_, start)| *start))
        };
        let addresses = channel.offsets().into_iter();
        Self {
            channel: index,
            part: place.map(|place| {
                let own = || vec![place.geometry.to_owned()];
                place.reference.clone().unwrap_or_else(own)
            }),
            at: place.map_or([0.0; 3], |p| std::array::from_fn(|axis| p.matrix[axis][3])),
            addresses: addresses
                .map(|offset| (part, offset.saturating_add(start - 1)))
                .collect(),
        }
    }
}

fn find_window(function: &Function, described: &[ChannelXml]) -> Option<Window> {
    let link = function.node.attribute("ModeMaster")?;
    let edge = |name| {
        let value = function.node.attribute(name).and_then(scaled);
        (value.unwrap_or(0) >> 24) as u8
    };
    let (from, to) = (edge("ModeFrom"), edge("ModeTo"));
    let to = to.max(from);
    if let Some(master) = described.iter().position(|c| c.name() == link) {
        return Some(Window { master, from, to });
    }
    described.iter().enumerate().find_map(|(master, channel)| {
        let (first, last) = channel.function_bytes(channel.function(link)?)?;
        // The function that is followed can cover less than the values given here, or the values
        // can be missing.
        let both = (from.max(first), to.min(last));
        let (from, to) = if both.0 <= both.1 && function.node.has_attribute("ModeTo") {
            both
        } else {
            (first, last)
        };
        Some(Window { master, from, to })
    })
}

/// Parts of the light with their own colour, or with their own dimmer if no part has a colour.
fn find_pixels(
    described: &[ChannelXml],
    placed: &[Placed],
) -> (Vec<Pixel>, BTreeMap<Vec<String>, u16>) {
    let with = |wanted: &dyn Fn(Attribute) -> bool, repeated: bool| {
        let mut found: Vec<(&Vec<String>, [f32; 3])> = Vec::new();
        for item in placed {
            let channel = &described[item.channel];
            let Some(part) = &item.part else { continue };
            // A repeated part is named after its reference, not after its geometry.
            if repeated && part.last().is_some_and(|name| name == channel.geometry) {
                continue;
            }
            let fits = channel
                .functions
                .iter()
                .any(|f| wanted(attribute(f.attribute)));
            if found.len() <= MAX_PIXELS && fits && !found.iter().any(|(known, _)| *known == part) {
                found.push((part, item.at));
            }
        }
        found
    };
    let mut found = with(&|a| a.is_colour() || a.is_filter(), false);
    if found.is_empty() {
        found = with(&|a| a == Attribute::Dimmer, true);
    }
    if found.len() < 2 || found.len() > MAX_PIXELS {
        return Default::default();
    }

    let across = |axis: usize| -> Vec<f32> { found.iter().map(|(_, at)| at[axis]).collect() };
    let spread = |values: &[f32]| {
        let highest = values.iter().copied().fold(f32::MIN, f32::max);
        highest - values.iter().copied().fold(f32::MAX, f32::min)
    };
    const SAME: f32 = 0.001;
    // The light shines along z, so its pixels lie side by side in x and y. Some lights are drawn
    // standing up instead.
    let x = across(0);
    let y = if spread(&across(1)) > SAME {
        across(1)
    } else {
        across(2)
    };
    let step = [&x, &y]
        .into_iter()
        .filter_map(|values| {
            let mut sorted = values.clone();
            sorted.sort_by(f32::total_cmp);
            let gaps = sorted.windows(2).map(|pair| pair[1] - pair[0]);
            gaps.filter(|gap| *gap > SAME).min_by(f32::total_cmp)
        })
        .min_by(f32::total_cmp);
    let left = x.iter().copied().fold(f32::MAX, f32::min);
    let top = y.iter().copied().fold(f32::MIN, f32::max);
    let round = |v: f32| (v * 100.0).round() / 100.0;
    let pixels = found.iter().enumerate().map(|(i, (part, _))| Pixel {
        label: part.join(" "),
        x: step.map_or(i as f32, |step| round((x[i] - left) / step)),
        y: step.map_or(0.0, |step| round((top - y[i]) / step)),
        ..Pixel::default()
    });
    let index = found.iter().zip(0u16..);
    (
        pixels.collect(),
        index.map(|((part, _), i)| ((*part).clone(), i)).collect(),
    )
}

fn set_pixel(draft: &mut Draft, pixel: Option<u16>) {
    draft.channel.pixel = pixel;
    for alternative in &mut draft.alternatives {
        alternative.draft.channel.pixel = pixel;
    }
}

/// The draft for one byte of a channel. Fine bytes only need to know which channel they belong to.
fn fine(coarse: &Draft, byte: u8) -> Draft {
    if byte == 0 {
        return coarse.clone();
    }
    let channel = |channel: &Channel| {
        if channel.attribute == Attribute::Unused {
            return channel.clone();
        }
        Channel {
            fine: byte,
            pixel: channel.pixel,
            ..Channel::new(channel.attribute)
        }
    };
    Draft {
        key: coarse.key.clone(),
        channel: channel(&coarse.channel),
        alternatives: coarse
            .alternatives
            .iter()
            .map(|a| DraftAlternative {
                draft: Draft::new(a.draft.key.clone(), channel(&a.draft.channel)),
                ..*a
            })
            .collect(),
    }
}

/// How the light output of a part of a shutter channel behaves.
#[derive(Clone, Copy, PartialEq)]
enum Light {
    Closed,
    Open,
    Strobe,
    /// Opens gradually.
    Fade,
    /// Random strobes, pulses and other programs.
    Program,
}

impl Part<'_> {
    fn light(&self) -> Option<Light> {
        let name = plain_attribute(self.gdtf);
        let shutter = name == "Shutter";
        let strobe = matches!(
            name.as_str(),
            "ShutterStrobe" | "StrobeRate" | "StrobeFrequency" | "StrobeModeStrobe"
        );
        if !shutter && !strobe {
            let program = name.starts_with("ShutterStrobe") || name.starts_with("StrobeMode");
            return match name.as_str() {
                "StrobeModeShutter" => Some(Light::Open),
                _ => program.then_some(Light::Program),
            };
        }
        Some(if sounds_closed(&self.label) {
            Light::Closed
        } else if sounds_open(&self.label) {
            Light::Open
        } else if strobe {
            Light::Strobe
        } else if self.physical == [0.0, 0.0] {
            Light::Closed
        } else if self.physical[0] == self.physical[1] {
            Light::Open
        } else {
            Light::Fade
        })
    }
}

fn plain_name(name: &str) -> String {
    let letters = name.chars().map(|c| {
        if c.is_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            ' '
        }
    });
    letters.collect()
}

fn sounds_closed(name: &str) -> bool {
    let name = plain_name(name);
    let mut words = name.split_whitespace();
    // "Closed to open" is a movement.
    let moves = name.contains("open") || name.contains(" to ");
    !moves && words.any(|w| w.starts_with("clos") || matches!(w, "blackout" | "off" | "shut"))
}

fn sounds_open(name: &str) -> bool {
    let name = plain_name(name);
    let mut words = name.split_whitespace();
    let moves = name.contains("clos") || name.contains(" to ") || name.contains("puls");
    !moves && words.any(|w| matches!(w, "open" | "opened" | "white" | "steady" | "on"))
}

/// The attribute that the channel's fader is for.
fn main_attribute(parts: &[Part]) -> Attribute {
    let width = |part: &Part| u32::from(part.to - part.from) + 1;
    let span = |wanted: &dyn Fn(&Part) -> bool| -> u32 {
        parts.iter().filter(|p| wanted(p)).map(width).sum()
    };
    // A real dimmer on a shared channel must be found, or the masters could not control it.
    if span(&|p| p.attribute == Attribute::Dimmer && p.physical[0] != p.physical[1]) > 16 {
        return Attribute::Dimmer;
    }
    let used = span(&|p| p.attribute != Attribute::Unused);
    if used == 0 {
        return Attribute::Unused;
    }
    if span(&|p| p.light().is_some()) * 2 >= used {
        let is = |wanted| parts.iter().any(|p| p.light() == Some(wanted));
        let steady = is(Light::Open) || span(&|p| p.attribute == Attribute::Unused) > 0;
        return if is(Light::Fade) || (is(Light::Closed) && steady) {
            Attribute::Shutter
        } else {
            Attribute::Strobe
        };
    }
    let mut spans: Vec<(Attribute, u32)> = Vec::new();
    for part in parts.iter().filter(|p| p.attribute != Attribute::Unused) {
        match spans.iter_mut().find(|(a, _)| *a == part.attribute) {
            Some((_, total)) => *total += width(part),
            None => spans.push((part.attribute, width(part))),
        }
    }
    let widest = spans.iter().map(|(_, width)| *width).max();
    let main = spans.iter().find(|(_, width)| Some(*width) == widest);
    main.map_or(OTHER, |(attribute, _)| *attribute)
}

/// The angles at both ends of a channel, if it has one movement.
fn degrees(attribute: Attribute, parts: &[Part]) -> Option<[f32; 2]> {
    if !matches!(
        attribute,
        Attribute::Pan | Attribute::Tilt | Attribute::Zoom
    ) {
        return None;
    }
    let own = || parts.iter().filter(|p| p.attribute == attribute);
    let (first, last) = (own().next()?, own().next_back()?);
    if own().filter(|p| p.first_of_function).count() > 1 {
        return None;
    }
    Some([first.physical[0], last.physical[1]])
}

/// Attributes with values that run smoothly from one end to the other, unlike wheels and programs.
fn runs_smoothly(attribute: Attribute) -> bool {
    use Attribute::*;
    attribute.is_colour()
        || attribute.is_filter()
        || matches!(attribute, Dimmer | Pan | Tilt | Iris | Zoom | Focus)
}

/// The ranges of a channel, with levels where the plain position would mix up different functions.
fn ranges(attribute: Attribute, parts: &[Part]) -> Vec<Range> {
    let shared = parts.iter().any(|p| p.gdtf != parts[0].gdtf);
    let mut ranges: Vec<Range> = Vec::new();
    let level = |attribute, start, end| {
        Some(Level {
            attribute,
            start,
            end,
        })
    };
    let light = matches!(
        attribute,
        Attribute::Dimmer | Attribute::Shutter | Attribute::Strobe
    );
    let has_open = parts.iter().any(|p| p.light() == Some(Light::Open));
    // Several strobes are extra buttons. The fader is for the first.
    let mut strobe: Option<usize> = None;
    let mut index = 0;
    while index < parts.len() {
        let part = &parts[index];
        let group = |other: &Part| other.gdtf == part.gdtf && !other.first_of_function;
        let mut range = Range {
            from: part.from,
            to: part.to,
            label: part.label.clone(),
            level: None,
            colours: part.colour.iter().cloned().collect(),
            ..Range::default()
        };
        index += 1;
        let [from, to] = part.physical;
        if part.attribute == attribute && runs_smoothly(attribute) {
            // The names inside a fader, such as "min" and "max", are not separate functions. They
            // only stay as buttons when the fader has the channel to itself.
            let start = index - 1;
            while parts.get(index).is_some_and(group) {
                index += 1;
            }
            let all = &parts[start..index];
            let [from, to] = if all.iter().all(|p| p.physical == part.physical) {
                [from, to]
            } else {
                [from, all[all.len() - 1].physical[1]]
            };
            let first = |wanted: &dyn Fn(&str) -> bool| all.iter().position(|p| wanted(&p.label));
            let turned = match attribute {
                // Pan, tilt and zoom have angles that tell the direction.
                Attribute::Pan | Attribute::Tilt | Attribute::Zoom | Attribute::Focus => false,
                // Files disagree about which end of an iris is 1, so its names come first.
                Attribute::Iris => match (first(&sounds_open), first(&sounds_closed)) {
                    (Some(open), Some(closed)) => open < closed,
                    (Some(open), None) => open == 0 && all.len() > 1,
                    (None, Some(closed)) => closed > 0,
                    _ => from > to,
                },
                _ => from > to,
            };
            let mixed = shared || turned || parts.len() > all.len();
            let says_enough =
                attribute == Attribute::Dimmer || attribute.is_colour() || attribute.is_filter();
            if !mixed && says_enough {
                continue;
            }
            if !mixed {
                ranges.extend(all.iter().filter(|p| !p.label.is_empty()).map(|p| Range {
                    from: p.from,
                    to: p.to,
                    label: p.label.clone(),
                    ..Range::default()
                }));
                continue;
            }
            range.to = all[all.len() - 1].to;
            range.label = if parts.len() > all.len() {
                words(part.gdtf)
            } else {
                String::new()
            };
            range.level = if from == to {
                let value = f32::from(from != 0.0);
                level(attribute, value, value)
            } else if turned {
                level(attribute, 1.0, 0.0)
            } else {
                level(attribute, 0.0, 1.0)
            };
            ranges.push(range);
            continue;
        }
        let kind = part.light().filter(|_| light);
        range.level = match kind {
            Some(Light::Closed) if attribute != Attribute::Strobe => level(attribute, 0.0, 0.0),
            Some(Light::Open) if attribute == Attribute::Strobe => level(attribute, 0.0, 0.0),
            Some(Light::Open) => level(attribute, 1.0, 1.0),
            Some(Light::Fade) if attribute == Attribute::Shutter && from > to => {
                level(attribute, 1.0, 0.0)
            }
            Some(Light::Fade) if attribute == Attribute::Shutter => level(attribute, 0.0, 1.0),
            Some(Light::Strobe) if strobe.is_none() => {
                strobe = Some(ranges.len());
                // The names inside a strobe, such as "slow" and "fast", are part of the fader.
                let start = index;
                while parts
                    .get(index)
                    .is_some_and(|p| group(p) && p.light() == Some(Light::Strobe))
                {
                    index += 1;
                }
                let last = &parts[index - 1];
                range.to = last.to;
                let to = last.physical[1];
                range.hertz = hertz([from, to]);
                if index > start {
                    range.label = "Strobe".into();
                }
                if from == to {
                    level(Attribute::Strobe, 1.0, 1.0)
                } else if from > to {
                    level(Attribute::Strobe, 1.0, 0.0)
                } else {
                    level(Attribute::Strobe, 0.0, 1.0)
                }
            }
            None if light && !has_open && part.attribute == Attribute::Unused => match attribute {
                Attribute::Strobe => level(attribute, 0.0, 0.0),
                Attribute::Shutter => level(attribute, 1.0, 1.0),
                _ => None,
            },
            _ => None,
        };
        // Values between two named positions need no button.
        if !range.label.is_empty() || range.level.is_some() || shared {
            if range.label.is_empty() {
                range.label = words(part.gdtf);
            }
            ranges.push(range);
        }
    }
    if let [Range {
        level: Some(only),
        hertz: None,
        ..
    }] = &ranges[..]
    {
        // One plain fader needs no range.
        if only.attribute == attribute && (only.start, only.end) == (0.0, 1.0) {
            return Vec::new();
        }
    }
    keep_in_reach(attribute, &mut ranges);
    ranges
}

/// The physical values of a strobe are flashes per second. Files that leave them out have 0 and 1.
fn hertz([from, to]: [f32; 2]) -> Option<[f32; 2]> {
    let (low, high) = (from.min(to), from.max(to));
    (low >= 0.0 && high > 1.0 && high <= 100.0).then_some([from, to])
}

/// "Gobo1PosRotate" without its number is "GoboPosRotate".
fn plain_attribute(name: &str) -> String {
    let (start, rest) = match name.find(|c: char| c.is_ascii_digit()) {
        Some(at) => name.split_at(at),
        None => (name, ""),
    };
    format!(
        "{start}{}",
        rest.trim_start_matches(|c: char| c.is_ascii_digit())
    )
}

fn attribute(name: &str) -> Attribute {
    use Attribute::*;
    let number: String = name
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    let second = |first, second| match number.as_str() {
        "" | "1" => first,
        "2" => second,
        _ => OTHER,
    };
    let plain = plain_attribute(name);
    match plain.as_str() {
        "Dimmer" => Dimmer,
        "Pan" => Pan,
        "Tilt" => Tilt,
        "PanRotate" => PanRotation,
        "TiltRotate" => TiltRotation,
        "PositionEffect" | "Effects" => Effect,
        "PositionEffectRate" | "EffectsRate" => EffectSpeed,
        "PositionMSpeed" | "GlobalMSpeed" => PanTiltSpeed,
        "Gobo" | "GoboSelectSpin" | "GoboSelectShake" | "GoboSelectEffects" | "GoboWheelIndex"
        | "GoboWheelSpin" | "GoboWheelShake" | "GoboWheelRandom" | "GoboWheelAudio" => {
            second(Gobo, Gobo2)
        }
        "GoboPos" | "GoboPosRotate" | "GoboPosShake" => second(GoboRotation, GoboRotation2),
        "Color" | "ColorWheelIndex" | "ColorWheelSpin" | "ColorWheelRandom" | "ColorWheelAudio" => {
            second(ColourWheel, ColourWheel2)
        }
        "ColorMacro" | "ColorEffects" => ColourPreset,
        "ColorAdd_R" | "ColorRGB_Red" => Red,
        "ColorAdd_G" | "ColorRGB_Green" => Green,
        "ColorAdd_B" | "ColorRGB_Blue" => Blue,
        "ColorAdd_C" => AddCyan,
        "ColorAdd_M" => AddMagenta,
        "ColorAdd_Y" => AddYellow,
        "ColorAdd_RY" => Amber,
        "ColorAdd_GY" => Lime,
        "ColorAdd_BM" => Indigo,
        "ColorAdd_W" => White,
        "ColorAdd_WW" => WarmWhite,
        "ColorAdd_CW" => ColdWhite,
        "ColorAdd_UV" => Uv,
        "ColorSub_C" | "ColorRGB_Cyan" => Cyan,
        "ColorSub_M" | "ColorRGB_Magenta" => Magenta,
        "ColorSub_Y" | "ColorRGB_Yellow" => Yellow,
        "CTO" | "CTC" | "CTB" => ColourTemperature,
        "Shutter" => Shutter,
        "Iris" => Iris,
        "Frost" | "FrostPulseOpen" | "FrostPulseClose" | "FrostRamp" => Frost,
        "Prism" | "PrismSelectSpin" | "PrismMacro" => Prism,
        "PrismPos" | "PrismPosRotate" => PrismRotation,
        "Zoom" => Zoom,
        "Focus" => Focus,
        "Fog" | "Haze" => Fog,
        "Control" | "Function" | "LampControl" | "LampPowerMode" | "DisplayIntensity"
        | "DMXInput" => Control,
        "NoFeature" | "Dummy" | "" => Unused,
        _ if plain.ends_with("Reset") || plain.ends_with("Mode") => Control,
        _ if plain.starts_with("ShutterStrobe") || plain.starts_with("StrobeMode") => Strobe,
        "StrobeRate" | "StrobeFrequency" => Strobe,
        _ => OTHER,
    }
}

/// True for names from the GDTF specification that have no attribute in Hertz. Other names come
/// from the maker of the file, who may have given them a better one for people to read.
fn is_standard(name: &str) -> bool {
    const STARTS: [&str; 26] = [
        "Animation",
        "BeamShaper",
        "Blade",
        "Blower",
        "CIE_",
        "Color",
        "DigitalZoom",
        "Effects",
        "Fan",
        "Focus",
        "Frost",
        "Gobo",
        "HSB_",
        "Iris",
        "KeyStone",
        "Media",
        "Model",
        "Play",
        "Prism",
        "Shaper",
        "Strobe",
        "Tint",
        "Video",
        "Zoom",
        "XYZ_",
        "FieldOfView",
    ];
    name.ends_with("MSpeed") || STARTS.iter().any(|start| name.starts_with(start))
}

/// "Gobo1PosRotate" becomes "Gobo 1 pos rotate".
fn words(name: &str) -> String {
    let mut result = String::new();
    let mut before = ' ';
    for c in name
        .replace("Color", "Colour")
        .replace("XYZ_", "Position_")
        .chars()
    {
        let c = if c == '_' { ' ' } else { c };
        let starts = (c.is_ascii_uppercase() && !before.is_ascii_uppercase())
            || (c.is_ascii_digit() != before.is_ascii_digit());
        if starts && !result.is_empty() && before != ' ' && c != ' ' {
            result.push(' ');
        }
        let first = result.is_empty() || before.is_ascii_uppercase();
        result.push(if first { c } else { c.to_ascii_lowercase() });
        before = c;
    }
    result
}

/// A DMX value such as "128/1" or "32768/2", scaled to four bytes.
fn scaled(text: &str) -> Option<u32> {
    let (value, bytes) = split_value(text)?;
    Some(value << (8 * (4 - bytes)))
}

/// The same value as a position from 0.0 to 1.0.
fn position(text: &str) -> Option<f32> {
    let (value, bytes) = split_value(text)?;
    let highest = u32::MAX >> (8 * (4 - bytes));
    Some((f64::from(value) / f64::from(highest)) as f32)
}

fn split_value(text: &str) -> Option<(u32, u32)> {
    let (value, bytes) = text.trim().split_once('/').unwrap_or((text.trim(), "1"));
    // An "s" at the end says how to fill up missing bytes, which makes no difference here.
    let bytes: u32 = bytes.trim_end_matches('s').trim().parse().ok()?;
    let bytes = bytes.clamp(1, 4);
    let value: u32 = value.trim().parse().ok()?;
    Some((value.min(u32::MAX >> (8 * (4 - bytes))), bytes))
}

/// The first and last coarse byte from `start` up to `end`. Nothing if another part starts at the
/// same byte.
fn bytes(start: u32, end: Option<u32>) -> Option<(u8, u8)> {
    let from = (start >> 24) as u8;
    let to = match end {
        Some(end) => ((end >> 24) as u8).checked_sub(1)?,
        None => 255,
    };
    (from <= to).then_some((from, to))
}

/// A DMX address such as "12" or "2.12", which is address 12 in the second universe.
fn address(text: &str) -> Option<u32> {
    let text = text.trim();
    let address = match text.split_once('.') {
        Some((universe, address)) => {
            let universe: u32 = universe.parse().ok()?;
            let before = universe.checked_sub(1)?.checked_mul(UNIVERSE_SIZE.into())?;
            before.checked_add(address.parse().ok()?)?
        }
        None => text.parse().ok()?,
    };
    (1..=u32::from(UNIVERSE_SIZE) * 64)
        .contains(&address)
        .then_some(address)
}

/// "{1,0,0,0.5}{0,1,0,0}{0,0,1,0}{0,0,0,1}", with the position at the end of each row.
fn matrix(text: &str) -> Option<[[f32; 4]; 4]> {
    let mut numbers = text
        .split(['{', '}', ',', ' '])
        .filter(|n| !n.is_empty())
        .map(|n| n.parse::<f32>().ok().filter(|n| n.is_finite()));
    let mut result = [[0.0; 4]; 4];
    for cell in result.iter_mut().flatten() {
        *cell = numbers.next()??;
    }
    Some(result)
}

fn multiply(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|row| std::array::from_fn(|c| (0..4).map(|i| a[row][i] * b[i][c]).sum()))
}

/// Turns a colour such as "0.3127,0.3290,100.0" (CIE x, y and brightness) into "#ffffff". Only the
/// colour counts, not how bright it is.
fn hex_colour(text: &str) -> Option<String> {
    let mut numbers = text.split(',').map(|n| n.trim().parse::<f32>().ok());
    let (x, y) = (numbers.next()??, numbers.next()??);
    let bright = numbers.next().flatten().unwrap_or(100.0);
    if bright <= 0.0 || y <= 0.0 || !x.is_finite() || !y.is_finite() {
        return None;
    }
    let (x, z) = (x / y, (1.0 - x - y) / y);
    let linear = [
        3.2406 * x - 1.5372 - 0.4986 * z,
        -0.9689 * x + 1.8758 + 0.0415 * z,
        0.0557 * x - 0.2040 + 1.0570 * z,
    ];
    let highest = linear.iter().copied().fold(0.0f32, f32::max);
    if highest <= 0.0 {
        return None;
    }
    let byte = linear.map(|c| {
        let c = (c / highest).max(0.0);
        let c = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (c * 255.0).round() as u8
    });
    Some(format!("#{:02x}{:02x}{:02x}", byte[0], byte[1], byte[2]))
}

#[cfg(test)]
mod tests {
    use super::Attribute::*;
    use super::*;
    use hertz_model::Values;

    fn channel(at: &str, geometry: &str, functions: &str) -> String {
        let start = functions.find("Attribute=\"").unwrap() + 11;
        let attribute = functions[start..].split('"').next().unwrap();
        format!(
            r#"<DMXChannel {at} Geometry="{geometry}"><LogicalChannel Attribute="{attribute}">
            {functions}</LogicalChannel></DMXChannel>"#
        )
    }

    fn function(attribute: &str, from: &str, physical: [f32; 2], more: &str) -> String {
        let [low, high] = physical;
        let end = if more.contains("<ChannelSet") {
            ""
        } else {
            "/>"
        };
        format!(
            r#"<ChannelFunction Attribute="{attribute}" DMXFrom="{from}" PhysicalFrom="{low}"
            PhysicalTo="{high}" {more}{end}"#
        )
    }

    fn file(geometries: &str, modes: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <GDTF DataVersion="1.2"><FixtureType Name="Spot 1" LongName="Spot One" Manufacturer="Acme"
              FixtureTypeID="0CCC66E4-CAA4-4476-AE7D-2EE24E89C69F">
            <AttributeDefinitions><Attributes><Attribute Name="Sparkle" Pretty="Sparkles"/></Attributes></AttributeDefinitions>
            <Wheels><Wheel Name="Colours">
              <Slot Name="Open" Color="0.3127,0.3290,100"/><Slot Name="Red" Color="0.64,0.33,21"/>
            </Wheel></Wheels>
            <Geometries>{geometries}</Geometries><DMXModes>{modes}</DMXModes>
            <Revisions><Revision Text="First" Date="2023-01-01T00:00:00"/><Revision Text="Better" Date="2024-02-03T10:00:00"/></Revisions>
            </FixtureType></GDTF>"#
        )
    }

    fn one_mode(channels: &[String]) -> Mode {
        let mode = format!(
            r#"<DMXMode Name="Standard" Geometry="Body"><DMXChannels>{}</DMXChannels></DMXMode>"#,
            channels.concat()
        );
        let profile = read_description(&file(r#"<Geometry Name="Body"/>"#, &mode)).unwrap();
        assert!(profile.is_valid());
        profile.modes[0].clone()
    }

    fn send(mode: &Mode, set: &[(Attribute, f32)], master: f32) -> Vec<u8> {
        let mut values: Values = mode.defaults();
        values.extend(set.iter().copied());
        mode.apply_master(&mut values, master);
        mode.encode(&values)
    }

    #[test]
    fn a_fixture_keeps_its_names_revision_and_id() {
        let dimmer = channel(
            r#"Offset="1""#,
            "Body",
            &function("Dimmer", "0/1", [0.0, 1.0], ""),
        );
        let mode = format!(
            r#"<DMXMode Name="A" Geometry="Body"><DMXChannels>{dimmer}</DMXChannels></DMXMode>
            <DMXMode Name="No DMX" Geometry="Body"><DMXChannels/></DMXMode>"#
        );
        let profile = read_description(&file(r#"<Geometry Name="Body"/>"#, &mode)).unwrap();
        assert_eq!(profile.id, "gdtf/0ccc66e4-caa4-4476-ae7d-2ee24e89c69f");
        assert_eq!(profile.name, "Spot 1");
        assert_eq!(profile.aliases, ["Spot One"]);
        assert_eq!(profile.source.unwrap().version, "2024-02-03, Better");
        assert_eq!(profile.modes.len(), 1);
    }

    #[test]
    fn one_channel_can_dim_and_strobe() {
        let functions = [
            function("Shutter1", "0/1", [0.0, 0.0], r#"Name="Closed""#),
            function("Dimmer", "8/1", [0.0, 1.0], ""),
            function("Shutter1Strobe", "135/1", [1.0, 25.0], ""),
            function("Shutter1", "240/1", [1.0, 1.0], r#"Name="Open""#),
        ];
        let mode = one_mode(&[channel(r#"Offset="1""#, "Body", &functions.concat())]);
        assert_eq!(mode.channels[0].attribute, Dimmer);
        assert_eq!(mode.channels[0].ranges[2].hertz, Some([1.0, 25.0]));
        assert_eq!(send(&mode, &[(Dimmer, 0.0)], 1.0), [0]);
        assert_eq!(send(&mode, &[(Dimmer, 1.0)], 1.0), [134]);
        assert_eq!(send(&mode, &[(Dimmer, 1.0), (Strobe, 1.0)], 1.0), [239]);
        assert_eq!(send(&mode, &[(Dimmer, 1.0), (Strobe, 1.0)], 0.0), [0]);
    }

    #[test]
    fn shutters_open_by_default_and_turned_channels_are_put_right() {
        let sets = |sets: &str| format!(">{sets}</ChannelFunction>");
        let iris = sets(
            r#"<ChannelSet Name="Open" DMXFrom="0/1"/><ChannelSet Name="Closed" DMXFrom="255/1"/>"#,
        );
        let shutter = [
            function(
                "Shutter1",
                "0/1",
                [0.0, 1.0],
                &sets(
                    r#"<ChannelSet Name="Closed" DMXFrom="0/1"/><ChannelSet Name="Open" DMXFrom="32/1"/>"#,
                ),
            ),
            function(
                "Shutter1Strobe",
                "64/1",
                [20.0, 1.0],
                &sets(
                    r#"<ChannelSet Name="Fast" DMXFrom="64/1"/><ChannelSet DMXFrom="65/1"/><ChannelSet Name="Slow" DMXFrom="95/1"/>"#,
                ),
            ),
            function(
                "Shutter1StrobeRandom",
                "96/1",
                [1.0, 20.0],
                r#"Name="Random""#,
            ),
        ];
        let mode = one_mode(&[
            channel(r#"Offset="1""#, "Body", &shutter.concat()),
            channel(
                r#"Offset="2,3""#,
                "Body",
                &function("Dimmer", "0/2", [1.0, 0.0], ""),
            ),
            channel(
                r#"Offset="4""#,
                "Body",
                &function("Iris", "0/1", [0.0, 1.0], &iris),
            ),
            channel(
                r#"Offset="5""#,
                "Body",
                &function("Sparkle", "0/1", [0.0, 1.0], ""),
            ),
        ]);
        // Rests with an open shutter, a dark dimmer that works the other way round and an open iris.
        assert_eq!(send(&mode, &[], 1.0), [47, 255, 255, 0, 0]);
        assert_eq!(
            send(&mode, &[(Dimmer, 1.0), (Strobe, 1.0)], 1.0)[..3],
            [64, 0, 0]
        );
        assert_eq!(send(&mode, &[(Strobe, 0.0001)], 1.0)[0], 95);
        assert_eq!(send(&mode, &[(Iris, 0.0)], 1.0)[3], 255);
        assert_eq!(send(&mode, &[(Shutter, 0.0)], 1.0)[0], 0);
        assert_eq!(mode.channels[4].label, "Sparkles");
        let labels: Vec<_> = mode.channels[0].ranges.iter().map(|r| &r.label).collect();
        assert_eq!(labels, ["Closed", "Open", "Strobe", "Random"]);
    }

    #[test]
    fn colour_wheels_show_their_colours() {
        let sets = r#"Wheel="Colours"><ChannelSet Name="" DMXFrom="0/1" WheelSlotIndex="1"/>
            <ChannelSet Name="Deep red" DMXFrom="10/1" WheelSlotIndex="2"/></ChannelFunction>"#;
        let functions = [
            function("Color1", "0/1", [0.0, 1.0], sets),
            function("Color1WheelSpin", "128/1", [-1.0, 1.0], r#"Name="Rainbow""#),
        ];
        let mode = one_mode(&[channel(r#"Offset="1""#, "Body", &functions.concat())]);
        let wheel = &mode.channels[0];
        assert_eq!(wheel.attribute, ColourWheel);
        let ranges: Vec<_> = wheel
            .ranges
            .iter()
            .map(|r| (r.from, r.to, r.label.as_str(), r.colours.join("")))
            .collect();
        assert_eq!(ranges[0], (0, 9, "Open", "#ffffff".into()));
        assert_eq!(
            (ranges[1].0, ranges[1].1, ranges[1].2),
            (10, 127, "Deep red")
        );
        assert!(ranges[1].3.starts_with("#ff0"), "{}", ranges[1].3);
        assert_eq!(ranges[2], (128, 255, "Rainbow", String::new()));
        assert_eq!(wheel.highlight, Some(4.0 / 255.0));
    }

    #[test]
    fn a_channel_can_change_with_another_channel() {
        let modes = [
            function("Control1", "0/1", [0.0, 1.0], r#"Name="Slow""#),
            function("Control1", "100/1", [0.0, 1.0], r#"Name="Fast""#),
        ];
        let follows = [
            function(
                "Effects1",
                "0/1",
                [0.0, 1.0],
                r#"ModeMaster="Body_Control1" ModeFrom="0/1" ModeTo="99/1""#,
            ),
            function(
                "Effects1Rate",
                "0/1",
                [0.0, 1.0],
                r#"ModeMaster="Body_Control1.Control1.Fast""#,
            ),
        ];
        let mode = one_mode(&[
            channel(r#"Offset="1""#, "Body", &modes.concat()),
            channel(r#"Offset="2""#, "Body", &follows.concat()),
        ]);
        assert_eq!(mode.channels[1].attribute, Effect);
        let other = &mode.channels[1].alternatives;
        assert_eq!(other.len(), 1);
        assert_eq!((other[0].slot, other[0].from, other[0].to), (0, 100, 255));
        assert_eq!(other[0].channel.attribute, EffectSpeed);
        let set = [(Effect, 0.2), (EffectSpeed, 1.0)];
        assert_eq!(send(&mode, &set, 1.0), [0, 51]);
        assert_eq!(send(&mode, &[set[0], set[1], (Control, 0.5)], 1.0)[1], 255);
    }

    #[test]
    fn repeated_parts_become_pixels() {
        let place = |x: f32| format!("{{1,0,0,{x}}}{{0,1,0,0}}{{0,0,1,0}}{{0,0,0,1}}");
        let reference = |i: u32| {
            format!(
                r#"<GeometryReference Name="Cell {i}" Geometry="Cell" Position="{}">
                <Break DMXBreak="2" DMXOffset="{}"/></GeometryReference>"#,
                place(i as f32 * 0.1),
                i * 4 + 1
            )
        };
        let geometries = format!(
            r#"<Geometry Name="Body">{}{}{}</Geometry><Beam Name="Cell"/>"#,
            reference(0),
            reference(1),
            reference(2)
        );
        let add = |n: u32, attribute| {
            let at = format!(r#"DMXBreak="Overwrite" Offset="{n}""#);
            channel(&at, "Cell", &function(attribute, "0/1", [0.0, 1.0], ""))
        };
        // The bar's own channels have a start address of their own.
        let dimmer = channel(
            r#"DMXBreak="1" Coarse="1" Fine="2""#,
            "Body",
            &function("Dimmer", "0/2", [0.0, 1.0], ""),
        );
        let mode = format!(
            r#"<DMXMode Name="Pixels" Geometry="Body"><DMXChannels>{dimmer}{}{}{}</DMXChannels></DMXMode>"#,
            add(1, "ColorAdd_R"),
            add(2, "ColorAdd_G"),
            add(3, "ColorAdd_B")
        );
        let profile = read_description(&file(&geometries, &mode)).unwrap();
        let mode = &profile.modes[0];
        assert_eq!(mode.name, "Pixels (next address at 3)");
        assert_eq!(mode.channels.len(), 2 + 11);
        assert_eq!(mode.channels[1].fine, 1);
        let pixels: Vec<_> = mode
            .pixels
            .iter()
            .map(|p| (p.label.as_str(), p.x, p.y))
            .collect();
        assert_eq!(
            pixels,
            [
                ("Cell 0", 0.0, 0.0),
                ("Cell 1", 1.0, 0.0),
                ("Cell 2", 2.0, 0.0)
            ]
        );
        let blue = &mode.channels[8];
        assert_eq!((blue.attribute, blue.pixel), (Blue, Some(1)));
        assert_eq!(mode.channels[5].attribute, Unused);
        let full = send(mode, &[(Dimmer, 1.0)], 1.0);
        assert_eq!(
            full,
            [255, 255, 255, 255, 255, 0, 255, 255, 255, 0, 255, 255, 255]
        );
        assert_eq!(send(mode, &[(Dimmer, 1.0)], 0.0)[..2], [0, 0]);
    }

    #[test]
    fn damaged_files_give_an_error() {
        assert!(read(std::io::Cursor::new(b"no zip")).is_err());
        assert!(read_description("<GDTF/>").is_err());
        assert!(read_description("<GDTF><FixtureType Name='x'>").is_err());
        // Parts that repeat each other forever.
        let geometries = r#"<Geometry Name="A"><GeometryReference Name="1" Geometry="A"/>
            <GeometryReference Name="2" Geometry="A"/></Geometry>"#;
        let red = channel(
            r#"Offset="1""#,
            "A",
            &function("ColorAdd_R", "0/1", [0.0, 1.0], ""),
        );
        let far = channel(
            r#"Offset="513""#,
            "A",
            &function("Dimmer", "0/1", [0.0, 1.0], ""),
        );
        let mode = |c: &str| {
            format!(r#"<DMXMode Name="M" Geometry="A"><DMXChannels>{c}</DMXChannels></DMXMode>"#)
        };
        let circular = read_description(&file(geometries, &mode(&red)));
        assert_eq!(circular.unwrap().modes[0].channels.len(), 1);
        let error = read_description(&file(geometries, &mode(&far))).unwrap_err();
        assert!(error.contains("one universe"), "{error}");
    }
}
