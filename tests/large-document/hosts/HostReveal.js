.pragma library

function read(test, url) {
    const request = new XMLHttpRequest();
    request.open("GET", url, false);
    request.send();
    test.verify(request.responseText.length > 0, String(url));
    return JSON.parse(request.responseText);
}

function canvasOf(item) {
    if (item.isBlockCanvas)
        return item;
    for (const child of item.children || []) {
        const found = canvasOf(child);
        if (found)
            return found;
    }
    return null;
}

function item(canvas, id) {
    return canvas.findBlockItem(canvas.workspaceItem, id);
}

function fromCall(test, canvas, fixture) {
    test.tryVerify(() => item(canvas, fixture.source), 2000, "nested call is in the editor");
    const source = item(canvas, fixture.source);
    test.compare(source.instruction.block_id, fixture.definition);
    const strand = canvas.strands.find(s => s.instructions[0]?.type === "BlockHeader"
        && s.instructions[0].block_id === source.instruction.block_id);
    test.verify(strand, "header for the persisted call reference");
    test.compare(strand.instructions[0].id, fixture.header);
    test.compare(item(canvas, fixture.header), null, "cold destination");
    test.verify(canvas.pendingBuilds() > 0);
    return strand;
}

function verifyReveal(test, canvas, strand, otherId) {
    const id = strand.instructions[0].id;
    const header = item(canvas, id);
    test.verify(header);
    test.compare(header.strandId, strand.id);
    test.compare(canvas.canvasState.flashId, id);
    test.verify(canvas.pendingBuilds() > 0, "unrelated block slots still pending after reveal");
    test.compare(item(canvas, otherId), null, "unrelated header still unloaded");
    test.tryVerify(() => {
        const at = header.mapToItem(canvas, 10, 10);
        return header.visible && at.x >= 0 && at.x < canvas.width
            && at.y >= 0 && at.y < canvas.height;
    });
}
