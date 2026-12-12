const ranks=require('../../out/company/four/ranks.json')
for(const [v,rows] of Object.entries(ranks))for(const [n,row] of rows.entries())console.log(v,n,row.slice(0,8).map(({g,hits,gap,joined})=>[g.dx,g.dy]+':'+Object.values(hits).map(a=>a.length).join('')+(joined?'+':'-')+gap).join(' '))
