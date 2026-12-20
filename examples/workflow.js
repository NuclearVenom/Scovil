const [input, output] = scovil.args;
if (!input || !output) throw Error("Pass an input directory and an existing output directory");
const { files } = await scovil.fs.find({ root: input, extensions: ["png", "jpg"] });
const results = [];
for (const file of files) {
  try {
    results.push(await scovil.image.resize({
      input: file.path,
      output: scovil.path.join(output, file.name),
      width: 800
    }));
  } catch (error) {
    results.push({ input: file.path, error: error.message });
  }
}
return results;
