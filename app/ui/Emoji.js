.pragma library

// The ones that people use most, by subject.
const groups = [
    { name: "emoji.smileys", all: "😀 😃 😄 😁 😆 😅 😂 🤣 🥲 😊 😇 🙂 🙃 😉 😌 😍 🥰 😘 😗 😙 😚 😋 😛 😝 😜 🤪 🤨 🧐 🤓 😎 🥸 🤩 🥳 😏 😒 😞 😔 😟 😕 🙁 😣 😖 😫 😩 🥺 😢 😭 😤 😠 😡 🤬 🤯 😳 🥵 🥶 😱 😨 😰 😥 😓 🤗 🤔 🤭 🤫 🤥 😶 😐 😑 😬 🙄 😯 😦 😧 😮 😲 🥱 😴 🤤 😪 😵 🤐 🥴 🤢 🤮 🤧 😷 🤒 🤕 🤑 🤠 😈 👿 💀 💩 🤡 👻 👽 🤖" },
    { name: "emoji.people", all: "👍 👎 👌 🤌 🤏 ✌️ 🤞 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ ✋ 🤚 🖐️ 🖖 👋 🤝 🙏 ✍️ 💪 👏 🙌 👐 🤲 👊 ✊ 🤛 🤜 💅 👀 🧠 👶 👦 👧 👨 👩 👴 👵 🙋 🙆 🙅 🤷 🤦 🙇 💃 🕺 🏃 🚶" },
    { name: "emoji.hearts", all: "❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❣️ 💕 💞 💓 💗 💖 💘 💝 💟 💋 💯 💢 💥 💫 💦 💨 🔥 ✨ ⭐ 🌟 🎉 🎊" },
    { name: "emoji.nature", all: "🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🐦 🐤 🦆 🦉 🐺 🐴 🦄 🐝 🦋 🐌 🐞 🐢 🐍 🐙 🦀 🐠 🐬 🐳 🌸 🌹 🌺 🌻 🌼 🌷 🌱 🌲 🌴 🌵 🍀 🍁 🍂 ☀️ ⛅ ☁️ 🌧️ ⛈️ ❄️ 🌈 🌙" },
    { name: "emoji.food", all: "🍎 🍊 🍋 🍌 🍉 🍇 🍓 🍒 🍑 🥭 🍍 🥥 🥑 🍅 🌽 🌶️ 🥕 🍞 🥐 🥚 🍳 🥩 🍗 🍔 🍟 🍕 🌭 🥪 🌮 🥗 🍜 🍝 🍲 🍣 🍤 🍚 🍙 🍦 🍰 🎂 🍫 🍬 🍭 🍿 ☕ 🍵 🧋 🥤 🍺 🍻 🥂 🍷" },
    { name: "emoji.things", all: "⚽ 🏀 🏐 🎾 🏸 🏓 🥇 🏆 🎮 🎲 🎵 🎶 🎤 🎸 📷 📱 💻 ⌚ 📺 💡 🔋 💰 💵 💳 🎁 🎈 📅 📌 📎 ✏️ 📚 📝 ✉️ 📦 🔑 🔒 🔨 💊 🚗 🏍️ 🚲 ✈️ 🚀 🏠 🏢 🏥 ⏰ ✅ ❌ ❓ ❗ ⚠️ 🆗 🔔" }
].map(group => ({ name: group.name, all: group.all.split(" ") }));
