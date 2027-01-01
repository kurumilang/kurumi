const socket = new WebSocket('ws://127.0.0.1:' + process.argv[2] + '/echo')
let start
const samples = []
const payload = 'k'.repeat(256)
function next() {
    start = performance.now()
    socket.send(payload)
}
socket.onopen = next
socket.onerror = () => process.exit(1)
socket.onmessage = event => {
    if (event.data !== payload) process.exit(1)
    samples.push(performance.now() - start)
    if (samples.length < 100) next()
    else {
        console.log(JSON.stringify(samples))
        socket.close()
    }
}
socket.onclose = () => { if (samples.length !== 100) process.exit(1) }
