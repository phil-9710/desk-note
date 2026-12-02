console.error("Refusing to deploy DeskList.");
console.error("This repo does not create Cloudflare resources or secrets.");
console.error("The owner deploys only after an explicit OK. Steps are in the root README, section \"Deploy later\".");
process.exit(1);
