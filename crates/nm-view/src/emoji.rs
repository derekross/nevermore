//! Emoji for the pickers: every standard emoji by group, with
//! words to search by. (Custom NIP-30 emoji come from your emoji list.)
//! The set and its names come from the `emojis` crate (Unicode's own list);
//! `EXTRA` adds our own search words on top.

use std::collections::HashMap;
use std::sync::OnceLock;

/// More words to find an emoji by: (ours, "emoji words; emoji words; …").
const EXTRA: &[(&str, &str)] = &[
    (
        "Smileys",
        "😀 grin happy smile; 😃 smile happy; 😄 laugh smile; 😁 beam grin; 😆 laugh squint; 😅 sweat laugh relief; 🤣 rofl rolling laugh; 😂 joy tears laugh lol; 🙂 slight smile; 🙃 upside down; 😉 wink; 😊 blush smile; 😇 halo innocent angel; 🥰 love hearts adore; 😍 heart eyes love; 🤩 star struck wow; 😘 kiss blow; 😋 yum tasty; 😛 tongue; 😜 wink tongue crazy; 🤪 zany crazy; 😝 squint tongue; 🤑 money rich; 🤗 hug hugging; 🤭 oops giggle; 🤫 shush quiet secret; 🤔 think thinking hmm; 🫡 salute; 🤐 zipper mouth; 🤨 raised eyebrow skeptical; 😐 neutral meh; 😑 expressionless; 😶 no mouth speechless; 🫥 dotted invisible; 😏 smirk; 😒 unamused; 🙄 eye roll; 😬 grimace awkward; 😌 relieved; 😔 pensive sad; 😪 sleepy; 🤤 drool; 😴 sleep zzz; 😷 mask sick; 🤒 thermometer ill; 🤕 hurt bandage; 🤢 nausea sick; 🤮 vomit; 🥵 hot; 🥶 cold freezing; 🥴 woozy drunk; 😵 dizzy; 🤯 mind blown exploding; 🤠 cowboy; 🥳 party celebrate; 🥸 disguise; 😎 cool sunglasses; 🤓 nerd geek; 🧐 monocle curious; 😕 confused; 🫤 diagonal mouth unsure; 😟 worried; 🙁 frown; 😮 open mouth surprised; 😯 hushed; 😲 astonished shocked; 😳 flushed embarrassed; 🥺 pleading puppy eyes; 🥹 holding back tears; 😦 frowning; 😧 anguished; 😨 fearful scared; 😰 anxious sweat; 😥 sad relieved; 😢 cry tear sad; 😭 sob crying; 😱 scream fear; 😖 confounded; 😣 persevere; 😞 disappointed; 😓 downcast sweat; 😩 weary tired; 😫 tired; 🥱 yawn bored; 😤 triumph huff; 😡 angry rage; 😠 angry mad; 🤬 cursing swearing; 😈 devil smiling; 👿 devil angry imp; 💀 skull dead; ☠️ skull crossbones; 💩 poop; 🤡 clown; 👹 ogre; 👻 ghost boo; 👽 alien; 👾 space invader game; 🤖 robot bot; 😺 cat smile; 😹 cat joy; 😻 cat heart eyes; 🙈 see no evil monkey; 🙉 hear no evil; 🙊 speak no evil",
    ),
    (
        "Hearts",
        "❤️ red heart love; 🧡 orange heart; 💛 yellow heart; 💚 green heart; 💙 blue heart; 💜 purple heart nostr; 🖤 black heart; 🤍 white heart; 🤎 brown heart; 🩷 pink heart; 🩵 light blue heart; 💔 broken heart; ❤️‍🔥 heart on fire; ❤️‍🩹 mending heart; 💕 two hearts; 💞 revolving hearts; 💓 beating heart; 💗 growing heart; 💖 sparkling heart; 💘 cupid arrow; 💝 heart ribbon gift; 💯 hundred 100 perfect; 💢 anger; 💥 boom collision; 💫 dizzy star; 💦 sweat drops; 💨 dash wind; 🕳️ hole; 💬 speech bubble; 💭 thought bubble; 💤 zzz sleep",
    ),
    (
        "Hands",
        "👋 wave hello bye; 🤚 raised back hand; 🖐️ hand fingers; ✋ raised hand stop high five; 🖖 vulcan; 👌 ok okay; 🤌 pinched fingers italian; 🤏 pinch small; ✌️ peace victory; 🤞 fingers crossed luck; 🫰 hand heart money; 🤟 love you; 🤘 rock horns metal; 🤙 call me shaka hang loose; 👈 point left; 👉 point right; 👆 point up; 👇 point down; ☝️ index up; 👍 thumbs up like yes +1; 👎 thumbs down dislike no; ✊ fist raised; 👊 fist bump punch; 🤛 left fist; 🤜 right fist; 👏 clap applause; 🙌 raising hands hooray; 🫶 heart hands; 👐 open hands; 🤲 palms up; 🤝 handshake deal; 🙏 pray please thanks folded; ✍️ writing; 💅 nail polish; 🤳 selfie; 💪 muscle strong flex; 🧠 brain smart; 👀 eyes look see; 👁️ eye; 👅 tongue; 👄 mouth lips; 🫦 biting lip",
    ),
    (
        "People",
        "👶 baby; 🧒 child; 👦 boy; 👧 girl; 🧑 person; 👨 man; 👩 woman; 🧓 older person; 👴 old man; 👵 old woman; 🧔 beard; 👮 police; 🕵️ detective; 💂 guard; 👷 construction worker; 🤴 prince; 👸 princess; 🧙 mage wizard; 🧚 fairy; 🧛 vampire; 🧜 merperson; 🧝 elf; 🧞 genie; 🧟 zombie; 🦸 superhero; 🦹 supervillain; 🥷 ninja; 🧑‍💻 technologist coder developer; 🧑‍🎤 singer; 🧑‍🎨 artist; 🧑‍🚀 astronaut; 🧑‍🍳 cook chef; 🧑‍🏫 teacher; 🧑‍🔬 scientist; 🫂 hug hugging people embrace; 🙋 raising hand; 🙇 bow; 🤦 facepalm; 🤷 shrug; 💁 tipping hand; 🙅 no gesture; 🙆 ok gesture; 🧏 deaf; 💃 dance dancer; 🕺 man dancing; 👯 bunny ears party; 🧘 yoga meditate; 🏃 run running; 🚶 walk; 🧗 climb; 🏄 surf; 🚴 bike cycling; 🏋️ lift weights gym",
    ),
    (
        "Animals",
        "🐶 dog puppy; 🐱 cat kitten; 🐭 mouse; 🐹 hamster; 🐰 rabbit bunny; 🦊 fox; 🐻 bear; 🐼 panda; 🐨 koala; 🐯 tiger; 🦁 lion; 🐮 cow; 🐷 pig; 🐸 frog; 🐵 monkey; 🐔 chicken; 🐧 penguin; 🐦 bird; 🐦‍⬛ black bird raven crow; 🐤 chick; 🦆 duck; 🦅 eagle; 🦉 owl; 🦇 bat; 🐺 wolf; 🐗 boar; 🐴 horse; 🦄 unicorn; 🐝 bee honey; 🐛 bug caterpillar; 🦋 butterfly; 🐌 snail; 🐞 ladybug; 🐜 ant; 🕷️ spider; 🦂 scorpion; 🐢 turtle; 🐍 snake; 🦎 lizard; 🦖 t-rex dinosaur; 🦕 sauropod dinosaur; 🐙 octopus; 🦑 squid; 🦐 shrimp; 🦀 crab rust; 🐡 blowfish; 🐠 tropical fish; 🐟 fish; 🐬 dolphin; 🐳 whale spouting; 🐋 whale; 🦈 shark; 🐊 crocodile; 🐘 elephant; 🦒 giraffe; 🦘 kangaroo; 🐫 camel; 🦙 llama; 🐐 goat; 🦌 deer; 🐕 dog; 🐈 cat; 🐈‍⬛ black cat; 🦔 hedgehog; 🦦 otter; 🦥 sloth; 🐉 dragon; 🐲 dragon face; 🦩 flamingo; 🦚 peacock; 🦜 parrot; 🕊️ dove peace; 🐾 paw prints",
    ),
    (
        "Nature",
        "🌵 cactus; 🎄 christmas tree; 🌲 evergreen tree; 🌳 tree; 🌴 palm tree; 🌱 seedling sprout grow; 🌿 herb; ☘️ shamrock; 🍀 four leaf clover luck; 🍁 maple leaf; 🍂 fallen leaves autumn; 🍃 leaves wind; 🍄 mushroom; 🌾 rice sheaf; 💐 bouquet flowers; 🌷 tulip; 🌹 rose; 🥀 wilted flower; 🌺 hibiscus; 🌸 cherry blossom; 🌼 blossom; 🌻 sunflower; 🌞 sun face; 🌝 full moon face; 🌚 new moon face; 🌕 full moon; 🌙 crescent moon night; 🌎 earth globe americas; 🌍 earth globe europe africa; 🌏 earth globe asia; 🪐 planet saturn ringed; 💫 dizzy; ⭐ star; 🌟 glowing star; ✨ sparkles magic; ⚡ zap lightning bolt bitcoin; ☄️ comet; 🔥 fire lit hot; 🌈 rainbow; ☀️ sun sunny; ⛅ partly cloudy; ☁️ cloud; 🌧️ rain; ⛈️ storm thunder; ❄️ snowflake snow cold; ☃️ snowman; 🌊 wave ocean sea; 💧 droplet water; 🌪️ tornado; 🌫️ fog",
    ),
    (
        "Food",
        "🍏 green apple; 🍎 apple; 🍐 pear; 🍊 orange tangerine; 🍋 lemon; 🍌 banana; 🍉 watermelon; 🍇 grapes; 🍓 strawberry; 🫐 blueberries; 🍒 cherries; 🍑 peach; 🥭 mango; 🍍 pineapple; 🥥 coconut; 🥝 kiwi; 🍅 tomato; 🍆 eggplant aubergine; 🥑 avocado; 🥦 broccoli; 🥕 carrot; 🌽 corn; 🌶️ hot pepper chili; 🥔 potato; 🧄 garlic; 🧅 onion; 🥐 croissant; 🍞 bread; 🥖 baguette; 🥨 pretzel; 🧀 cheese; 🥚 egg; 🍳 cooking fried egg; 🥞 pancakes; 🧇 waffle; 🥓 bacon; 🥩 steak meat; 🍗 chicken leg; 🍔 burger hamburger; 🍟 fries; 🍕 pizza; 🌭 hot dog; 🥪 sandwich; 🌮 taco; 🌯 burrito; 🥗 salad; 🍝 spaghetti pasta; 🍜 ramen noodles; 🍣 sushi; 🍱 bento; 🍛 curry; 🍚 rice; 🥟 dumpling; 🍤 tempura shrimp; 🍦 ice cream soft; 🍩 doughnut donut; 🍪 cookie; 🎂 birthday cake; 🍰 cake slice; 🧁 cupcake; 🥧 pie; 🍫 chocolate; 🍬 candy; 🍭 lollipop; 🍯 honey; ☕ coffee hot; 🫖 teapot; 🍵 tea; 🧋 bubble tea boba; 🥤 cup straw; 🍺 beer; 🍻 cheers beers; 🥂 champagne toast; 🍷 wine; 🥃 whiskey tumbler; 🍸 cocktail martini; 🍹 tropical drink; 🧉 mate; 🍾 bottle popping celebrate",
    ),
    (
        "Activity",
        "⚽ soccer football; 🏀 basketball; 🏈 american football; ⚾ baseball; 🎾 tennis; 🏐 volleyball; 🏉 rugby; 🎱 billiards 8 ball; 🏓 ping pong; 🏸 badminton; 🥊 boxing glove; 🥋 martial arts; ⛳ golf; ⛸️ ice skate; 🎿 ski; 🏂 snowboard; 🏆 trophy win; 🥇 gold medal first; 🥈 silver medal; 🥉 bronze medal; 🏅 medal; 🎖️ military medal; 🎗️ ribbon; 🎫 ticket; 🎟️ admission tickets; 🎪 circus tent; 🎭 theater masks; 🎨 art palette paint; 🎬 clapper film movie; 🎤 microphone sing; 🎧 headphones; 🎼 music score; 🎹 piano keyboard; 🥁 drum; 🎷 saxophone; 🎺 trumpet; 🎸 guitar; 🎻 violin; 🎲 dice game; ♟️ chess pawn; 🎯 bullseye target dart; 🎳 bowling; 🎮 video game controller; 🕹️ joystick; 🧩 puzzle piece; 🪁 kite; 🎉 party popper tada celebrate; 🎊 confetti; 🎈 balloon; 🎁 gift present; 🎀 ribbon bow",
    ),
    (
        "Travel",
        "🚗 car; 🚕 taxi; 🚙 suv; 🚌 bus; 🏎️ race car; 🚓 police car; 🚑 ambulance; 🚒 fire engine; 🚚 truck delivery; 🚜 tractor; 🛵 scooter; 🏍️ motorcycle; 🚲 bicycle bike; 🛴 kick scooter; 🚂 train locomotive; 🚆 train; 🚇 metro; ✈️ airplane plane flight; 🛫 departure; 🛬 arrival; 🚀 rocket launch moon; 🛸 ufo flying saucer; 🚁 helicopter; ⛵ sailboat; 🚤 speedboat; 🛳️ ship cruise; ⚓ anchor; 🗺️ map; 🧭 compass; 🏔️ mountain snow; ⛰️ mountain; 🌋 volcano; 🏕️ camping; 🏖️ beach umbrella; 🏝️ island; 🏠 house home; 🏡 house garden; 🏢 office building; 🏰 castle; 🗼 tower; 🗽 statue of liberty; 🌉 bridge night; 🌃 night city; 🌆 cityscape dusk; 🌅 sunrise; 🌄 sunrise mountains; 🎡 ferris wheel; 🎢 roller coaster",
    ),
    (
        "Objects",
        "⌚ watch time; 📱 phone mobile; 💻 laptop computer; ⌨️ keyboard; 🖥️ desktop computer; 🖨️ printer; 🖱️ mouse computer; 💾 floppy disk save; 💿 cd disc; 📷 camera photo; 📸 camera flash; 📹 video camera; 🎥 movie camera; 📺 tv television; 📻 radio; 🎙️ studio microphone podcast; ⏰ alarm clock; ⏳ hourglass; 📡 satellite antenna; 🔋 battery; 🔌 plug; 💡 bulb idea light; 🔦 flashlight; 🕯️ candle; 🧯 fire extinguisher; 💸 money flying; 💵 dollar banknote; 💰 money bag; 🪙 coin bitcoin sats; 💳 credit card; 💎 gem diamond; ⚖️ scales justice; 🔧 wrench; 🔨 hammer; ⚒️ hammer pick; 🛠️ tools; ⛏️ pick mine pow; 🔩 nut bolt; ⚙️ gear settings; 🔗 link chain; ⛓️ chains; 🧲 magnet; 🔫 water pistol; 💣 bomb; 🔪 knife; 🗡️ dagger; ⚔️ swords; 🛡️ shield; 🔮 crystal ball; 🧿 nazar amulet; 💈 barber; ⚗️ alembic; 🔭 telescope; 🔬 microscope; 💊 pill; 💉 syringe; 🩺 stethoscope; 🧬 dna; 🦠 microbe; 🧪 test tube; 🌡️ thermometer; 🧹 broom; 🧺 basket; 🧻 toilet paper; 🚽 toilet; 🛁 bathtub; 🔑 key; 🗝️ old key; 🔐 locked key; 🔒 lock locked secure private; 🔓 unlocked; 🚪 door; 🛏️ bed; 🛋️ couch; 🪑 chair; 🖼️ framed picture; 🛍️ shopping bags; 🛒 shopping cart; 📦 package box; 📫 mailbox; ✉️ envelope email; 📩 envelope arrow; 📝 memo note write; 📄 page document; 📰 newspaper news; 📚 books read; 📖 open book; 🔖 bookmark; 🏷️ label tag; 📌 pushpin pin; 📎 paperclip; ✂️ scissors; 🗑️ wastebasket trash; 📅 calendar date; 📆 tear-off calendar; 📈 chart up increasing; 📉 chart down decreasing; 📊 bar chart; 📋 clipboard; 🗂️ dividers; 🗳️ ballot box vote poll; ✏️ pencil; 🖊️ pen; 🖌️ paintbrush; 🔍 magnifying glass search; 🔎 search right",
    ),
    (
        "Symbols",
        "✅ check mark done yes; ☑️ check box; ✔️ check; ❌ cross no wrong; ❎ cross mark button; ➕ plus add; ➖ minus; ➗ divide; ✖️ multiply; ♾️ infinity; ‼️ double exclamation; ⁉️ interrobang; ❓ question; ❔ white question; ❕ white exclamation; ❗ exclamation; ⚠️ warning; 🚸 children crossing; ⛔ no entry; 🚫 prohibited forbidden; 🔞 18 adult nsfw; 📵 no phones; ♻️ recycle; 🔰 beginner; ⚜️ fleur de lis; 🔱 trident; 📛 name badge; ⭕ circle; 🟢 green circle; 🟡 yellow circle; 🟠 orange circle; 🔴 red circle live; 🟣 purple circle; 🔵 blue circle; ⚫ black circle; ⚪ white circle; 🟥 red square; 🟪 purple square; ⬛ black square; ⬜ white square; 🔺 red triangle up; 🔻 red triangle down; 🔸 orange diamond small; 🔹 blue diamond small; 🔶 orange diamond; 🔷 blue diamond; 💠 diamond dot; 🔘 radio button; ▶️ play; ⏸️ pause; ⏹️ stop; ⏺️ record; ⏭️ next track; ⏮️ previous track; 🔀 shuffle; 🔁 repeat; 🔂 repeat one; 🔄 refresh arrows; 🔃 clockwise arrows; ⬆️ up arrow; ⬇️ down arrow; ⬅️ left arrow; ➡️ right arrow; ↗️ up right arrow; ↘️ down right arrow; ↙️ down left arrow; ↖️ up left arrow; ↩️ return left; ↪️ return right; 🔝 top; 🔜 soon; 🆕 new; 🆓 free; 🆗 ok button; 🆒 cool button; 🆙 up button; 🆘 sos help; ℹ️ info information; 🔤 abc; #️⃣ hash number; *️⃣ asterisk; 0️⃣ zero; 1️⃣ one; 2️⃣ two; 3️⃣ three; 4️⃣ four; 5️⃣ five; 6️⃣ six; 7️⃣ seven; 8️⃣ eight; 9️⃣ nine; 🔟 ten; ©️ copyright; ®️ registered; ™️ trademark; 💲 dollar sign; 💱 currency exchange; 🎵 music note; 🎶 music notes; 〰️ wavy dash; ➰ curly loop; ✳️ eight spoked asterisk; ❇️ sparkle; ☮️ peace symbol; ☯️ yin yang; ♈ aries; 🔔 bell notification; 🔕 bell slash mute; 📣 megaphone; 📢 loudspeaker announce",
    ),
    (
        "Flags",
        "🏁 chequered flag finish; 🚩 red flag; 🎌 crossed flags; 🏴 black flag; 🏳️ white flag; 🏳️‍🌈 rainbow flag pride; 🏳️‍⚧️ transgender flag; 🏴‍☠️ pirate flag; 🇺🇸 usa united states america; 🇬🇧 uk united kingdom britain; 🇨🇦 canada; 🇲🇽 mexico; 🇧🇷 brazil; 🇦🇷 argentina; 🇩🇪 germany; 🇫🇷 france; 🇪🇸 spain; 🇮🇹 italy; 🇵🇹 portugal; 🇳🇱 netherlands; 🇨🇭 switzerland; 🇸🇻 el salvador; 🇯🇵 japan; 🇰🇷 south korea; 🇨🇳 china; 🇮🇳 india; 🇦🇺 australia; 🇳🇿 new zealand; 🇿🇦 south africa; 🇳🇬 nigeria; 🇰🇪 kenya; 🇺🇦 ukraine; 🇪🇺 european union",
    ),
];

struct Entry {
    emoji: &'static str,
    name: &'static str,
    /// Lowercase words to match: its name, its shortcodes, and ours.
    words: Vec<String>,
}

fn title(group: emojis::Group) -> &'static str {
    use emojis::Group::*;
    match group {
        SmileysAndEmotion => "Smileys",
        PeopleAndBody => "People",
        AnimalsAndNature => "Animals & nature",
        FoodAndDrink => "Food & drink",
        TravelAndPlaces => "Travel & places",
        Activities => "Activities",
        Objects => "Objects",
        Symbols => "Symbols",
        Flags => "Flags",
    }
}

fn split(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase)
}

/// Every emoji in Unicode's order, by group.
fn all() -> &'static [(&'static str, Vec<Entry>)] {
    static ALL: OnceLock<Vec<(&'static str, Vec<Entry>)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut extra: HashMap<&str, &str> = HashMap::new();
        for (_, list) in EXTRA {
            for entry in list.split("; ") {
                if let Some((e, words)) = entry.split_once(' ')
                    && let Some(known) = emojis::get(e)
                {
                    extra.insert(known.as_str(), words);
                }
            }
        }
        emojis::Group::iter()
            .map(|group| {
                let entries = group
                    .emojis()
                    .map(|e| {
                        let mut words: Vec<String> = split(e.name()).collect();
                        words.extend(e.shortcodes().flat_map(split));
                        words.extend(extra.get(e.as_str()).into_iter().flat_map(|w| split(w)));
                        words.sort();
                        words.dedup();
                        Entry { emoji: e.as_str(), name: e.name(), words }
                    })
                    .collect();
                (title(group), entries)
            })
            .collect()
    })
}

/// Emoji matching `query` (every word must start one of its words), or all
/// of them when it's empty: each group's title, with its (emoji, name)s.
pub fn find(query: &str) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    let asked: Vec<String> = split(query).collect();
    all()
        .iter()
        .map(|(group, entries)| {
            let found = entries
                .iter()
                .filter(|entry| asked.iter().all(|w| entry.words.iter().any(|n| n.starts_with(w.as_str()))))
                .map(|entry| (entry.emoji, entry.name))
                .collect::<Vec<_>>();
            (*group, found)
        })
        .filter(|(_, found)| !found.is_empty())
        .collect()
}

/// The same as JSON: [{group, items: [{e, n}]}].
pub fn search(query: &str) -> serde_json::Value {
    find(query)
        .into_iter()
        .map(|(group, found)| {
            let items: Vec<_> = found.into_iter().map(|(e, n)| serde_json::json!({ "e": e, "n": n })).collect();
            serde_json::json!({ "group": group, "items": items })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    fn hits(query: &str) -> Vec<String> {
        super::search(query)
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["items"].as_array().unwrap().clone())
            .map(|i| i["e"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn emoji_search() {
        let all = super::search("");
        assert_eq!(all.as_array().unwrap().len(), 9);
        // The whole standard set, not a selection.
        assert!(hits("").len() > 1800, "{}", hits("").len());
        let fire = hits("fire");
        assert!(fire.iter().any(|e| e == "🔥") && fire.iter().any(|e| e == "❤️‍🔥"));
        // By its own name, by part of a word, and by more than one word.
        assert!(hits("hug").iter().any(|e| e == "🫂"));
        assert!(hits("HUG").iter().any(|e| e == "🫂"));
        assert_eq!(hits("people hug"), ["🫂"]);
        // By a shortcode, and by a word of ours.
        assert!(hits("thumbsup").iter().any(|e| e == "👍"));
        assert!(hits("nostr").iter().any(|e| e == "💜"));
        assert!(hits("raven").iter().any(|e| e == "🐦‍⬛"));
        assert!(hits("zzzqqq").is_empty());
    }

    /// Every one of our own entries names an emoji that exists.
    #[test]
    fn extra_words_name_real_emoji() {
        for g in super::EXTRA {
            for entry in g.1.split("; ") {
                let (e, n) = entry.split_once(' ').unwrap_or_else(|| panic!("bad entry {entry:?}"));
                assert!(!n.is_empty(), "{entry:?}");
                assert!(emojis::get(e).is_some(), "not an emoji: {entry:?}");
            }
        }
    }
}
