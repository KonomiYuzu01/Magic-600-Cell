import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// The Nexus cards of the reduced round (rate.py --round, key C). Escape returns to rating.
FocusScope {
    id: cardsView
    objectName: "cardsView"

    function showCard() {
        interestField.text = cards.interest
        bridgeBox.currentIndex = cards.bridgeIndex
        placeBox.currentIndex = cards.placeIndex
        cardNoteField.text = cards.cardNote
    }

    function saveCard() {
        if (cards.save(interestField.text, bridgeBox.currentIndex, placeBox.currentIndex, cardNoteField.text))
            grid.forceActiveFocus()
    }

    Keys.onPressed: function(event) {
        if (event.key === Qt.Key_Escape) {
            rate.closeCards()
            event.accepted = true
        }
    }

    Rectangle {
        anchors.fill: parent
        color: "#202124"
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 10

        Label {
            objectName: "cardsHeader"
            Layout.fillWidth: true
            text: cards.headerText
            textFormat: Text.PlainText
            color: "#eeeeee"
            wrapMode: Text.WordWrap
            font.pixelSize: 16
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 16

            GridView {
                id: grid
                objectName: "cardsGrid"
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                focus: true
                cellWidth: 140
                cellHeight: 116
                model: cards.items
                keyNavigationEnabled: true
                onCurrentIndexChanged: if (currentIndex !== cards.current) cards.select(currentIndex)
                ScrollBar.vertical: ScrollBar {}
                delegate: Item {
                    id: cell
                    required property var modelData
                    required property int index
                    width: grid.cellWidth
                    height: grid.cellHeight

                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: 3
                        radius: 4
                        color: cell.index === cards.current ? "#34405a" : "transparent"
                        border.width: cell.modelData.hasCard ? 2 : 1
                        border.color: cell.modelData.hasCard ? "#8ab4f8" : "#4a4d52"
                    }
                    Image {
                        anchors.fill: parent
                        anchors.margins: 9
                        source: cell.modelData.url
                        asynchronous: true
                        fillMode: Image.PreserveAspectFit
                        sourceSize.width: 128
                        sourceSize.height: 96
                    }
                    Label {
                        anchors.left: parent.left
                        anchors.bottom: parent.bottom
                        anchors.margins: 6
                        text: (cell.modelData.loved ? "loved · " : "") + cell.modelData.tier + (cell.modelData.hasCard ? " · card" : "")
                        textFormat: Text.PlainText
                        color: "#eeeeee"
                        font.pixelSize: 11
                        background: Rectangle { color: "#b0202124"; radius: 2 }
                        padding: 2
                    }
                    MouseArea {
                        anchors.fill: parent
                        onClicked: {
                            cards.select(cell.index)
                            grid.forceActiveFocus()
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.preferredWidth: 400
                Layout.maximumWidth: 400
                Layout.fillHeight: true
                spacing: 8
                enabled: cards.current >= 0

                Image {
                    objectName: "cardImage"
                    Layout.fillWidth: true
                    Layout.preferredHeight: 280
                    source: cards.currentUrl
                    asynchronous: true
                    fillMode: Image.PreserveAspectFit
                    sourceSize.width: 400
                    sourceSize.height: 280
                }
                Label {
                    Layout.fillWidth: true
                    text: cards.currentCaption
                    textFormat: Text.PlainText
                    color: "#aaaaaa"
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
                TextField {
                    id: interestField
                    objectName: "interestField"
                    Layout.fillWidth: true
                    maximumLength: 120
                    placeholderText: "What interests you in this image, in one line"
                    onAccepted: cardsView.saveCard()
                }
                ComboBox {
                    id: bridgeBox
                    objectName: "bridgeBox"
                    Layout.fillWidth: true
                    model: cards.bridgeLabels
                    displayText: currentIndex < 0 ? "Bridge to the 600-cell" : currentText
                }
                ComboBox {
                    id: placeBox
                    objectName: "placeBox"
                    Layout.fillWidth: true
                    model: cards.placeLabels
                    displayText: currentIndex < 0 ? "Place where it could show" : currentText
                }
                TextField {
                    id: cardNoteField
                    objectName: "cardNoteField"
                    Layout.fillWidth: true
                    maximumLength: 300
                    placeholderText: "Note (optional)"
                    onAccepted: cardsView.saveCard()
                }
                RowLayout {
                    Button {
                        objectName: "saveCard"
                        text: "Save card"
                        onClicked: cardsView.saveCard()
                    }
                    Button {
                        objectName: "deleteCard"
                        text: "Delete card"
                        enabled: cards.hasCard
                        onClicked: cards.remove()
                    }
                }
                Label {
                    objectName: "cardsStatus"
                    Layout.fillWidth: true
                    text: cards.message
                    textFormat: Text.PlainText
                    color: "#dddddd"
                    wrapMode: Text.WordWrap
                }
                Item { Layout.fillHeight: true }
            }
        }

        Label {
            objectName: "cardsEmpty"
            Layout.fillWidth: true
            visible: cards.items.length === 0
            text: "No image is liked in the round yet. Escape returns to rating."
            textFormat: Text.PlainText
            color: "#dddddd"
        }

        Label {
            Layout.fillWidth: true
            text: "Click an image or use the arrow keys · write what interests you, choose a bridge and a place, Enter or Save card · Escape returns to rating. The card text goes into the K2 brief; class B images stay private."
            textFormat: Text.PlainText
            color: "#aaaaaa"
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    Connections {
        target: cards
        function onCurrentChanged() {
            if (grid.currentIndex !== cards.current) grid.currentIndex = cards.current
            cardsView.showCard()
        }
    }

    Component.onCompleted: {
        grid.currentIndex = cards.current
        showCard()
    }
}
