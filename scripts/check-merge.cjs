// Invoked by the ignored Rust converter test, with a private temporary directory.
const fs = require("fs");
const assert = require("assert/strict");
const {V2NIMClient} = require("node-nim");
const dir = process.argv[1];
const client = new V2NIMClient();
let status = 1;
try {
  client.init({appkey:"offline-converter", appDataPath:dir, enableV2CloudConversation:false});
  const converter = client.messageConverter;
  const [header,...lines] = fs.readFileSync(dir+"/rune.txt","utf8").split("\n");
  assert.equal(JSON.parse(header).message_count, 2);
  const back = lines.map((line, i) => {
    const message = converter.messageDeserialization(line);
    assert.equal(message.senderId,"alice");
    assert.equal(message.receiverId,"bob");
    assert.equal(message.messageClientId,"msg-"+i);
    assert.equal(message.text,"消息 "+i+"\n第二行");
    assert.equal(JSON.parse(message.serverExtension).mergedMessageNickKey,"爱丽丝");
    return converter.messageSerialization(message);
  });
  fs.writeFileSync(dir+"/electron.txt",[header,...back].join("\n"));
  const favorite = JSON.parse(fs.readFileSync(dir+"/rune-favorite.json","utf8"));
  const message = converter.messageDeserialization(favorite.message);
  assert.equal(favorite.senderName, "爱丽丝");
  assert.equal(message.messageClientId, "msg-0");
  assert.equal(message.text, "消息 0\n第二行");
  assert.equal(message.messageType, 0);
  favorite.message = converter.messageSerialization(message);
  fs.writeFileSync(dir+"/electron-favorite.json",JSON.stringify(favorite));
  status = 0;
} catch (error) {
  console.error(error);
} finally {
  client.uninit();
  process.exit(status);
}
