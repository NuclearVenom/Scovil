// Run from a scratch directory with fixture.png, fixture.pdf and fixture.mp4.
// All packages must be installed. This script never overwrites existing files.
function check(value, label) {
  if (!value) throw new Error(label);
}
const input = "fixture.png";
const info = await scovil.image.info({input});
check(info.width === 1024 && info.height === 768, "image dimensions");
await scovil.image.convert({input, output:"photo.jpg"});
const rotated = await scovil.image.rotate({input:"photo.jpg",output:"turn.png"});
check(rotated.width === 768 && rotated.height === 1024, "rotation");
const crop = await scovil.image.crop({input,x:2,y:3,width:50,height:30,output:"crop.png"});
check(crop.width === 50 && crop.height === 30, "crop");
await scovil.image.flip({input:"crop.png",output:"flip.png"});
const page = await scovil.pdf.rotate({input:"fixture.pdf",output:"turn.pdf",degrees:90});
check(page.pages === 1, "PDF rotation");
const blank = await scovil.pdf.text({input:"turn.pdf"});
check(!blank.text.trim(), "blank page");
await scovil.media.frame({input:"fixture.mp4",output:"frame.png"});
const frame = await scovil.image.info({input:"frame.png"});
check(frame.width === 320 && frame.height === 240, "video frame");
await scovil.text.write({text:"name,count\napple,3\n",output:"items.csv"});
const table = await scovil.csv.read({input:"items.csv"});
check(table.rows[0][1] === "3", "CSV");
await scovil.archive.create({inputs:["items.csv","frame.png"],output:"check.zip"});
const {entries} = await scovil.archive.list({input:"check.zip"});
check(entries.includes("items.csv") && entries.includes("frame.png"), "ZIP");
const units = scovil.import("utilities");
check((await units["units.convert"]({from:"km",to:"m",value:5})).value === 5000, "import");
return {passed:true};
