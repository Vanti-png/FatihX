// SPDX-License-Identifier: GPL-3.0-or-later
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('fx', {
  state: () => ipcRenderer.invoke('state'),
  patch: (changes) => ipcRenderer.send('patch', changes),
  cmd: (name, arg) => ipcRenderer.send('cmd', name, arg),
  reply: (data) => ipcRenderer.send('reply', data),
  onState: (callback) => ipcRenderer.on('state', (_e, state) => callback(state)),
  onCmd: (callback) => ipcRenderer.on('cmd', (_e, name, arg) => callback(name, arg))
});
