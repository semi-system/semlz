import QtQuick
import QtQuick.Controls.Basic

// All choices, by subject. A new one is a row on a page here and a property of Preferences.
Item {
    id: settings

    required property AccountController accounts
    required property MessageModel messages
    property string page: "looks"
    readonly property var pages: [
        { name: "looks", icon: "palette", title: "Giao diện", body: looks },
        { name: "news", icon: "bell", title: "Thông báo", body: news },
        { name: "messages", icon: "chat", title: "Tin nhắn", body: writing },
        { name: "privacy", icon: "lock", title: "Riêng tư", body: privacy },
        { name: "data", icon: "data", title: "Dữ liệu", body: data },
        { name: "about", icon: "info", title: "Giới thiệu", body: about }
    ]

    Rectangle {
        id: list
        width: Math.min(230, parent.width * 0.3)
        height: parent.height
        color: Theme.sidebar

        Text {
            x: 20
            height: 64
            verticalAlignment: Text.AlignVCenter
            text: "Cài đặt"
            color: Theme.text
            font { pixelSize: 20; weight: Font.DemiBold }
        }
        Column {
            y: 64
            x: 8
            width: parent.width - 16
            spacing: 2

            Repeater {
                model: settings.pages

                AbstractButton {
                    id: entry
                    required property var modelData
                    readonly property bool here: settings.page === modelData.name

                    objectName: "page " + modelData.name
                    width: parent.width
                    height: 42
                    text: modelData.title
                    onClicked: settings.page = modelData.name
                    background: Rectangle {
                        radius: 10
                        color: entry.here ? Theme.selected : entry.hovered ? Theme.hover : "transparent"
                        border { width: entry.visualFocus ? 2 : 0; color: Theme.accent }
                    }
                    Icon {
                        x: 12
                        anchors.verticalCenter: parent.verticalCenter
                        name: entry.modelData.icon
                        size: 20
                        color: entry.here ? Theme.accent : Theme.dim
                    }
                    contentItem: Text {
                        leftPadding: 44
                        verticalAlignment: Text.AlignVCenter
                        text: entry.text
                        color: Theme.text
                        font { pixelSize: 15; weight: entry.here ? Font.DemiBold : Font.Normal }
                    }
                }
            }
        }
        Rectangle {
            anchors.right: parent.right
            width: 1
            height: parent.height
            color: Theme.line
        }
    }
    Flickable {
        anchors { left: list.right; right: parent.right; top: parent.top; bottom: parent.bottom }
        contentHeight: page.height + 60
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        Column {
            id: page
            x: 36
            y: 0
            width: Math.min(parent.width - 72, 640)
            spacing: 10

            Text {
                height: 64
                verticalAlignment: Text.AlignVCenter
                text: settings.pages.find(entry => entry.name === settings.page).title
                color: Theme.text
                font { pixelSize: 20; weight: Font.DemiBold }
            }
            Loader {
                width: parent.width
                sourceComponent: settings.pages.find(entry => entry.name === settings.page).body
            }
        }
    }

    component Heading: Text {
        topPadding: 10
        color: Theme.dim
        font { pixelSize: 13; weight: Font.DemiBold }
    }

    Component {
        id: looks

        Column {
            spacing: 10

            SettingRow {
                title: "Màu nền"
                Segmented {
                    options: [{ value: "system", text: "Theo hệ thống" }, { value: "light", text: "Sáng" }, { value: "dark", text: "Tối" }]
                    value: Preferences.theme
                    onChosen: value => Preferences.theme = value
                }
            }
            SettingRow {
                title: "Cỡ chữ tin nhắn"
                Segmented {
                    options: [{ value: 13, text: "Nhỏ" }, { value: 15, text: "Vừa" }, { value: 17, text: "Lớn" }, { value: 20, text: "Rất lớn" }]
                    value: Preferences.textSize
                    onChosen: value => Preferences.textSize = value
                }
            }
            SettingRow {
                title: "Danh sách hội thoại"
                Segmented {
                    options: [{ value: false, text: "Thoáng" }, { value: true, text: "Gọn" }]
                    value: Preferences.compactList
                    onChosen: value => Preferences.compactList = value
                }
            }
            Heading { text: "Độ mượt" }
            SettingRow {
                title: "Tốc độ khung hình"
                detail: "Màn hình đang dùng: " + Math.round(Screen.refreshRate || 60) + " Hz"
                Segmented {
                    options: [{ value: 0, text: "Theo màn hình" }, { value: 60, text: "60" }, { value: 120, text: "120" }]
                    value: Preferences.frameRate
                    onChosen: value => Preferences.frameRate = value
                }
            }
            Heading { text: "Khởi động" }
            SettingRow {
                title: "Mở cùng máy tính"
                detail: "Chạy sẵn ở khay hệ thống khi bật máy"
                ToggleSwitch {
                    objectName: "startWithSystem"
                    text: "Mở cùng máy tính"
                    checked: Preferences.startWithSystem
                    onToggled: Preferences.startWithSystem = checked
                }
            }
            SettingRow {
                title: "Khi đóng cửa sổ"
                detail: Preferences.stayInTray ? "Vẫn nhận tin và báo cho bạn" : "Không nhận tin cho đến khi mở lại"
                Segmented {
                    options: [{ value: true, text: "Thu xuống khay" }, { value: false, text: "Thoát hẳn" }]
                    value: Preferences.stayInTray
                    onChosen: value => Preferences.stayInTray = value
                }
            }
        }
    }
    Component {
        id: news

        Column {
            spacing: 10

            SettingRow {
                title: "Báo khi có tin nhắn mới"
                ToggleSwitch {
                    objectName: "notify"
                    text: "Báo khi có tin nhắn mới"
                    checked: Preferences.notify
                    onToggled: Preferences.notify = checked
                }
            }
            SettingRow {
                enabled: Preferences.notify
                opacity: enabled ? 1 : 0.5
                title: "Hiện người gửi và nội dung"
                detail: "Tắt nếu người khác hay nhìn thấy màn hình của bạn"
                ToggleSwitch {
                    objectName: "notifyContent"
                    text: "Hiện người gửi và nội dung"
                    checked: Preferences.notifyContent
                    onToggled: Preferences.notifyContent = checked
                }
            }
        }
    }
    Component {
        id: writing

        Column {
            spacing: 10

            SettingRow {
                title: "Gửi tin bằng"
                detail: Preferences.enterSends ? "Shift + Enter để xuống dòng" : "Enter để xuống dòng"
                Segmented {
                    options: [{ value: true, text: "Enter" }, { value: false, text: "Ctrl + Enter" }]
                    value: Preferences.enterSends
                    onChosen: value => Preferences.enterSends = value
                }
            }
            SettingRow {
                title: "Tin đã thu hồi"
                detail: ({
                    ask: "Hiện là đã thu hồi, bấm “Xem lại” để đọc",
                    show: "Luôn hiện nội dung, kèm dấu đã thu hồi",
                    hide: "Không hiện trong cuộc trò chuyện"
                })[Preferences.recalled] + ". Chỉ có nội dung nếu tin đã tới máy này."
                Segmented {
                    options: [{ value: "ask", text: "Bấm để xem" }, { value: "show", text: "Luôn hiện" }, { value: "hide", text: "Ẩn" }]
                    value: Preferences.recalled
                    onChosen: value => Preferences.recalled = value
                }
            }
        }
    }
    Component {
        id: privacy

        Column {
            id: privacyPage
            spacing: 10
            readonly property bool online: settings.accounts.status === AccountController.Online
            // The service refuses while there is no connection.
            function ask() {
                if (online)
                    settings.accounts.loadSettings();
            }
            Component.onCompleted: ask()
            onOnlineChanged: ask()

            Heading { text: "Của tài khoản, trên mọi thiết bị" }
            SettingRow {
                readonly property bool known: settings.accounts.settingsKnown

                enabled: known && privacyPage.online
                opacity: enabled ? 1 : 0.5
                title: "Trạng thái “Đã xem”"
                detail: !known ? privacyPage.online ? "Đang hỏi máy chủ…" : "Cần có kết nối"
                      : settings.accounts.showsSeen ? "Bạn và người khác thấy khi nào tin được xem, nếu họ cũng bật"
                      : "Đang tắt: không ai thấy “đã xem”, kể cả bạn"
                ToggleSwitch {
                    objectName: "showsSeen"
                    text: "Trạng thái “Đã xem”"
                    checked: settings.accounts.showsSeen
                    onToggled: {
                        settings.accounts.setShowsSeen(checked);
                        // What it shows is what the service says.
                        checked = Qt.binding(() => settings.accounts.showsSeen);
                    }
                }
            }
            Heading { text: "Của máy này" }
            SettingRow {
                title: "Cho người khác biết bạn đã xem"
                detail: "Tắt thì " + Application.displayName + " không báo khi bạn đọc, còn bạn vẫn thấy “đã xem” của họ"
                ToggleSwitch {
                    objectName: "tellSeen"
                    text: "Cho người khác biết bạn đã xem"
                    checked: Preferences.tellSeen
                    onToggled: Preferences.tellSeen = checked
                }
            }
            SettingRow {
                title: "Cho người khác biết bạn đang nhập"
                detail: "Tắt thì bạn vẫn thấy khi họ đang nhập"
                ToggleSwitch {
                    objectName: "tellTyping"
                    text: "Cho người khác biết bạn đang nhập"
                    checked: Preferences.tellTyping
                    onToggled: Preferences.tellTyping = checked
                }
            }
        }
    }
    Component {
        id: data

        Column {
            spacing: 10
            Component.onCompleted: settings.messages.measurePictures()

            SettingRow {
                title: "Ảnh lưu trên máy này"
                detail: settings.messages.pictureSpace ? "Đang dùng " + settings.messages.pictureSpace + ", tối đa 500 MB. Xóa rồi vẫn tải lại được khi cần." : "Đang tính…"
                ActionButton {
                    objectName: "clearPictures"
                    text: "Xóa"
                    onClicked: settings.messages.clearPictures()
                }
            }
            SettingRow {
                title: "Tin nhắn và ảnh được mã hóa"
                detail: settings.accounts.keysInFile ? "Máy này không có kho khóa, nên khóa nằm trong một tệp chỉ bạn đọc được."
                                                     : "Khóa nằm trong kho khóa của hệ điều hành."
            }
        }
    }
    Component {
        id: about

        Column {
            spacing: 10

            SettingRow {
                title: Application.displayName + " " + Application.version
                detail: "Ứng dụng nhắn tin không chính thức cho Zalo. Không liên quan đến và không được Zalo hay VNG xác nhận."
            }
            SettingRow {
                title: "Giấy phép"
                detail: "Apache 2.0. Dùng Qt theo giấy phép LGPL 3.0 và FFmpeg theo giấy phép LGPL 2.1."
            }
        }
    }
}
