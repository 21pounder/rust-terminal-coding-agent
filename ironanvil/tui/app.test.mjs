import test from 'node:test';
import assert from 'node:assert/strict';
import {EventEmitter} from 'node:events';
import {PassThrough} from 'node:stream';
import {setTimeout as delay} from 'node:timers/promises';
import React from 'react';
import {render} from 'ink';
import {App} from './app.mjs';
import {Keyboard, viewport} from './keyboard.mjs';

test('cursor movement and deletion operate on full graphemes', () => {
    const keys = new Keyboard(() => {}, () => {}, () => {});
    keys.ready();
    keys.paste('码👩‍💻e\u0301');
    keys.key('', {leftArrow: true});
    keys.key('', {backspace: true});
    assert.equal(keys.draft.text, '码e\u0301');
    assert.equal(viewport(keys.draft, 10).x, 2);
    keys.key('', {delete: true});
    assert.equal(keys.draft.text, '码');
    keys.key('a', {ctrl: true});
    keys.key('中', {});
    assert.equal(keys.draft.text, '中码');
    assert.equal(viewport(keys.draft, 2).x, 0);
});

test('running turns accept drafts and queue messages, Escape clears the queue first', () => {
    const sent = [];
    const keys = new Keyboard(event => sent.push(event), () => {}, () => {});
    keys.ready();
    for (const text of ['first', 'second', 'third']) {
        keys.paste(text);
        keys.key('', {return: true});
    }
    assert.deepEqual(sent, [{type: 'submit', text: 'first'}]);
    keys.ready();
    assert.equal(sent[1].text, 'second');
    keys.key('草稿', {});
    keys.key('', {escape: true});
    assert.equal(keys.queue.length, 0);
    assert.equal(sent.length, 2);
    keys.key('', {escape: true});
    assert.deepEqual(sent[2], {type: 'cancel'});
    keys.ready();
    keys.key('', {upArrow: true});
    assert.equal(keys.draft.text, 'third');
    keys.key('', {downArrow: true});
    assert.equal(keys.draft.text, '草稿');
});

test('Ctrl+C interrupts an active question and a second press exits globally', () => {
    const sent = [];
    const keys = new Keyboard(event => sent.push(event), () => {}, () => sent.push('exit'));
    keys.prompt = {id: 1, confirm: true};
    keys.key('c', {ctrl: true});
    keys.key('c', {ctrl: true, eventType: 'repeat'});
    keys.key('y', {});
    assert.deepEqual(sent, [{type: 'cancel'}]);
    keys.key('c', {ctrl: true});
    assert.equal(sent.at(-1), 'exit');
});

// Drive Ink with raw terminal bytes, including bracketed paste, instead of
// invoking the handlers directly. The backend receives only semantic events.
test('global Ink input routes paste and modal keystrokes without losing the draft', async t => {
    const stdin = new PassThrough();
    stdin.isTTY = true;
    stdin.ref = stdin.unref = () => {};
    stdin.setRawMode = enabled => { stdin.isRaw = enabled; };
    const stdout = new PassThrough();
    Object.assign(stdout, {columns: 80, rows: 24, isTTY: true});
    let screen = '';
    stdout.setEncoding('utf8');
    stdout.on('data', chunk => { screen += chunk; });
    const backend = Object.assign(new EventEmitter(), {
        stdin: new PassThrough(), stdout: new PassThrough(), exitCode: null,
    });
    const sent = [];
    backend.stdin.on('data', chunk => sent.push(JSON.parse(chunk.toString())));
    const instance = render(React.createElement(App, {backend}), {
        stdin, stdout, stderr: stdout, exitOnCtrlC: false, interactive: true, patchConsole: false,
    });
    t.after(() => instance.unmount());
    const event = async data => {
        backend.stdout.write(JSON.stringify(data) + '\n');
        await delay(50);
    };
    const type = async value => {
        stdin.write(value);
        await delay(50);
    };
    await event({type: 'ready', model: 'mock'});
    assert.equal(stdin.isRaw, true);
    await type('\x1b[200~中文\r\n测试\x1b[201~');
    assert.deepEqual(sent, []);
    await type('\r');
    assert.deepEqual(sent.shift(), {type: 'submit', text: '中文\n测试'});
    await event({type: 'chunk', text: 'streaming'});
    await type('draft');
    await event({type: 'prompt', id: 1, confirm: true, label: 'Approve edit?'});
    await type('\x1b[200~y\r\x1b[201~');
    assert.deepEqual(sent, []);
    await type('\r');
    assert.deepEqual(sent.shift(), {type: 'answer', id: 1, text: 'n'});
    await event({type: 'prompt', id: 2, confirm: false, label: 'Which file?'});
    await type('源码\r');
    assert.deepEqual(sent.shift(), {type: 'answer', id: 2, text: '源码'});
    await event({type: 'ready', model: 'mock'});
    await type('\x1b[D!\r');
    assert.deepEqual(sent.shift(), {type: 'submit', text: 'draf!t'});
    assert.match(screen, /streaming/);
    await type('\x03');
    assert.deepEqual(sent.shift(), {type: 'cancel'});
    await event({type: 'ready', model: 'mock'});
    await type('\x04');
    await instance.waitUntilExit();
    assert.equal(stdin.isRaw, false);
    assert.deepEqual(sent, [{type: 'exit'}]);
});
