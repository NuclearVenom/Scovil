const scales = new Map([["m", 1], ["ft", 0.3048], ["km", 1000]]);
if (!scales.has(input.from) || !scales.has(input.to)) throw Error("expected m, km or ft");
return {value: input.value * scales.get(input.from) / scales.get(input.to)};
